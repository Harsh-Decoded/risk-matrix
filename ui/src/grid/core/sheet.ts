// One sheet (a tab above the grid) is a saved look of the grid: its sub-table levels and how they open, and one column
// layout per table. Every level keeps its own table layout (keyed by the level's column), so hiding a column in the
// Underlying table never touches the Client table above it. Sheets are stored as the grid's saved layouts on the
// server; a stored body holds only what differs from the built-in look.
import type { DraftColumn } from './columnDraft'
import { clampWidth } from './columns'
import type { FooterSummary } from './gridColumn'
import { readFormulas, type Formula } from './formulas'
import { isGroup, sanitizeFilter, type FilterNode, type Group } from '@/lib/filters'
import type { RankDir } from './rank'
import { sanitizeFormat, sanitizeRules, type ColumnFormat, type StyleRule } from './styles'
import type { Unit } from './numberFormat'

/**
 * How the levels show: both open a row's table under it inside the one scroll, `bands` as lines tied by a rail, `boxes`
 * as framed sub-tables with their own small toolbar.
 */
export type SubMode = 'bands' | 'boxes'
export const SUB_MODES: readonly SubMode[] = ['bands', 'boxes']
/** Each way in words, as Group by offers it and the tools name it. */
export const MODE_WORDS: Record<SubMode, string> = { bands: 'Bands', boxes: 'Sub tables' }

/** One column of one table, as far as it differs from the schema's own look. */
export type ColumnLayout = {
  id: string
  visible?: boolean
  width?: number
  /** stays at the left while the table scrolls sideways */
  pinned?: boolean
  /** drawn inside another column's cell (the column before it, or the host the schema names: client code + name) */
  join?: boolean
  summary?: FooterSummary
  /** the user's format of the column (number format, colour, alignment, bar, scale, word colours, live changes) */
  format?: ColumnFormat
}

/** Top / bottom N of a column: the table keeps the lines whose figure is among the N largest or smallest. */
export type RankFilter = { field: string; dir: RankDir; n: number }

export type TableLayout = {
  /** column ids in display order; columns not listed follow in the schema's order */
  order?: string[]
  columns?: ColumnLayout[]
  sorting?: { id: string; desc: boolean }[]
  /** the table's filter (header funnels): the rows' table filters the rows, a level's table its groups */
  filter?: Group
  /** top / bottom N per column, applied after the filter (a level's table: among the groups under the same row) */
  ranks?: RankFilter[]
  /** style rules: when a condition holds, a cell or the whole row takes a look */
  rules?: StyleRule[]
}

export type SheetBody = {
  v: 2
  /** sub-table levels, outermost first (column ids); none = one flat table */
  levels: string[]
  sub: SubMode
  /** column layout per table: `rows` = the data rows, `level.<columnId>` = a level's table */
  tables: Record<string, TableLayout>
  /** the unit every money column shows in unless the column says otherwise */
  money?: Unit
  /** the user's formula columns of the rows (each a column of the rows' table) */
  formulas?: Formula[]
}

export const ROWS_TABLE = 'rows'
export const levelTable = (columnId: string) => `level.${columnId}`

export function defaultSheet(): SheetBody {
  return { v: 2, levels: [], sub: 'bands', tables: {} }
}

const isRecord = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v)
const SUMMARIES: readonly FooterSummary[] = ['sum', 'min', 'max', 'avg', 'count', 'none']

function columnOf(v: unknown, known: (id: string) => boolean): ColumnLayout | null {
  if (!isRecord(v) || typeof v.id !== 'string' || !known(v.id)) return null
  const out: ColumnLayout = { id: v.id }
  if (typeof v.visible === 'boolean') out.visible = v.visible
  if (typeof v.width === 'number' && Number.isFinite(v.width)) out.width = clampWidth(v.width)
  if (typeof v.pinned === 'boolean') out.pinned = v.pinned
  if (typeof v.join === 'boolean') out.join = v.join
  if (typeof v.summary === 'string' && (SUMMARIES as readonly string[]).includes(v.summary)) out.summary = v.summary as FooterSummary
  const format = sanitizeFormat(v.format)
  if (format) out.format = format
  return out
}

function tableOf(v: unknown, known: (id: string) => boolean): TableLayout {
  if (!isRecord(v)) return {}
  const out: TableLayout = {}
  if (Array.isArray(v.order)) out.order = [...new Set(v.order.filter((x): x is string => typeof x === 'string' && known(x)))]
  if (Array.isArray(v.columns)) {
    const seen = new Set<string>()
    out.columns = v.columns.flatMap((c) => {
      const col = columnOf(c, known)
      if (!col || seen.has(col.id)) return []
      seen.add(col.id)
      return [col]
    })
  }
  if (Array.isArray(v.sorting))
    out.sorting = v.sorting.flatMap((s) => (isRecord(s) && typeof s.id === 'string' && known(s.id) ? [{ id: s.id, desc: !!s.desc }] : []))
  const filter = keepFields(sanitizeFilter(v.filter), known)
  if (filter.items.length) out.filter = filter
  if (Array.isArray(v.ranks)) {
    const seen = new Set<string>()
    const ranks = v.ranks.flatMap((r): RankFilter[] => {
      if (!isRecord(r) || typeof r.field !== 'string' || !known(r.field) || seen.has(r.field)) return []
      if ((r.dir !== 'top' && r.dir !== 'bottom') || typeof r.n !== 'number' || !Number.isFinite(r.n)) return []
      seen.add(r.field)
      return [{ field: r.field, dir: r.dir, n: Math.min(10000, Math.max(1, Math.round(r.n))) }]
    })
    if (ranks.length) out.ranks = ranks
  }
  const rules = sanitizeRules(v.rules, known)
  if (rules.length) out.rules = rules
  return out
}

/**
 * Brings a stored or imported body into shape: unknown levels and columns are dropped (a column the screen no longer has),
 * anything malformed falls back to the built-in look (a way of showing the levels the grid does not offer opens as bands).
 * `knownColumn` says which ids each table can hold. The body's own formula columns may be levels and columns too.
 */
export function sanitizeSheet(input: unknown, levelColumns: ReadonlySet<string>, knownColumn: (table: string, id: string) => boolean): SheetBody {
  const base = defaultSheet()
  if (!isRecord(input)) return base
  // the body's own formulas are columns of the rows too
  const formulas = readFormulas(input.formulas)
  const formulaIds = new Set(formulas.map((f) => f.id))
  const levelOk = (x: unknown): x is string => typeof x === 'string' && (levelColumns.has(x) || formulaIds.has(x))
  const levels = Array.isArray(input.levels) ? [...new Set(input.levels.filter(levelOk))].slice(0, 8) : []
  const sub = (SUB_MODES as readonly unknown[]).includes(input.sub) ? (input.sub as SubMode) : base.sub
  const tables: Record<string, TableLayout> = {}
  if (isRecord(input.tables))
    for (const [key, t] of Object.entries(input.tables)) {
      if (key !== ROWS_TABLE && !key.startsWith('level.')) continue
      const table = tableOf(t, (id) => knownColumn(key, id) || formulaIds.has(id))
      if (Object.keys(table).length) tables[key] = table
    }
  const money = input.money === 'thousands' || input.money === 'lakhs' || input.money === 'crores' || input.money === 'short' ? input.money : undefined
  return { v: 2, levels, sub, tables, ...(money ? { money } : {}), ...(formulas.length ? { formulas } : {}) }
}

/** A filter without the conditions on columns the screen no longer has. */
function keepFields(g: Group, known: (field: string) => boolean): Group {
  const items: FilterNode[] = []
  for (const it of g.items) {
    if (isGroup(it)) {
      const sub = keepFields(it, known)
      if (sub.items.length) items.push(sub)
    } else if (known(it.field)) items.push(it)
  }
  return { join: g.join, items }
}

const NO_TABLE: TableLayout = {}
/** The layout of one table (one shared empty layout when the sheet says nothing about it, so it never looks new). */
export const tableLayout = (sheet: SheetBody, table: string): TableLayout => sheet.tables[table] ?? NO_TABLE

/** One column's change in one table: the patch merges into what the column had. */
export function setColumn(sheet: SheetBody, table: string, id: string, patch: Omit<ColumnLayout, 'id'>): SheetBody {
  const t = tableLayout(sheet, table)
  const columns = [...(t.columns ?? [])]
  const at = columns.findIndex((c) => c.id === id)
  const next = { ...(at >= 0 ? columns[at] : { id }), ...patch, id }
  if (at >= 0) columns[at] = next
  else columns.push(next)
  return { ...sheet, tables: { ...sheet.tables, [table]: { ...t, columns } } }
}

/** Widths of columns of one table, by id. */
export const setWidths = (sheet: SheetBody, table: string, widths: ReadonlyMap<string, number>): SheetBody =>
  [...widths].reduce((next, [id, width]) => setColumn(next, table, id, { width }), sheet)

/**
 * The Columns dialog's result in one table: the columns in the dialog's order, and each column whose shown, pinned or
 * joined state changed from `base` (the columns as the dialog opened) written into its layout.
 */
export function applyColumns(sheet: SheetBody, table: string, base: readonly DraftColumn[], draft: readonly DraftColumn[]): SheetBody {
  const was = new Map(base.map((c) => [c.id, c]))
  let next = sheet
  for (const c of draft) {
    const o = was.get(c.id)
    if (o && o.visible === c.visible && o.fixed === c.fixed && o.join === c.join) continue
    next = setColumn(next, table, c.id, { visible: c.visible, pinned: c.fixed, join: c.join })
  }
  const order = draft.map((c) => c.id)
  const same = order.length === base.length && order.every((id, i) => base[i]?.id === id)
  if (same) return next
  const t = tableLayout(next, table)
  return { ...next, tables: { ...next.tables, [table]: { ...t, order } } }
}

/**
 * The formula columns replaced (none: the field goes). A formula that is gone leaves nothing behind: its level, and in any
 * table its place, sort, format, and the filters on it (which would let no row through).
 */
export function setFormulas(sheet: SheetBody, formulas: readonly Formula[]): SheetBody {
  const kept = new Set(formulas.map((f) => f.id))
  const gone = new Set((sheet.formulas ?? []).filter((f) => !kept.has(f.id)).map((f) => f.id))
  // a formula that was a level takes its level's table with it
  const tables = gone.size
    ? Object.fromEntries(
        Object.entries(sheet.tables)
          .filter(([key]) => !(key.startsWith('level.') && gone.has(key.slice('level.'.length))))
          .map(([key, t]) => [key, tableOf(t, (id) => !gone.has(id))]),
      )
    : sheet.tables
  const levels = gone.size && sheet.levels.some((id) => gone.has(id)) ? sheet.levels.filter((id) => !gone.has(id)) : sheet.levels
  const next: SheetBody = { ...sheet, levels, tables, formulas: [...formulas] }
  if (!formulas.length) delete next.formulas
  return next
}

/** A table's style rules replaced. */
export function setRules(sheet: SheetBody, table: string, rules: readonly StyleRule[]): SheetBody {
  const t = tableLayout(sheet, table)
  const out: TableLayout = { ...t, rules: [...rules] }
  if (!rules.length) delete out.rules
  return { ...sheet, tables: { ...sheet.tables, [table]: out } }
}

/** A table's filter changed (header funnels, chips). */
export function setFilter(sheet: SheetBody, table: string, f: (g: Group) => Group): SheetBody {
  const t = tableLayout(sheet, table)
  const next = f(t.filter ?? { join: 'and', items: [] })
  const out: TableLayout = { ...t, filter: next }
  if (!next.items.length) delete out.filter
  return { ...sheet, tables: { ...sheet.tables, [table]: out } }
}

/** A column's top / bottom N in one table, or none (null). */
export function setRank(sheet: SheetBody, table: string, field: string, rank: Omit<RankFilter, 'field'> | null): SheetBody {
  const t = tableLayout(sheet, table)
  const ranks = [...(t.ranks ?? []).filter((r) => r.field !== field), ...(rank ? [{ field, ...rank }] : [])]
  const out: TableLayout = { ...t, ranks }
  if (!ranks.length) delete out.ranks
  return { ...sheet, tables: { ...sheet.tables, [table]: out } }
}

/** Every condition and top / bottom N of the tables `keys` taken away (the chips' Clear filters). */
export function clearFilters(sheet: SheetBody, keys: readonly string[]): SheetBody {
  const tables = { ...sheet.tables }
  for (const key of keys) {
    const { filter: _filter, ranks: _ranks, ...rest } = tableLayout(sheet, key)
    tables[key] = rest
  }
  return { ...sheet, tables }
}

/** A table's sort: one column, or none (`desc` null). */
export function setSort(sheet: SheetBody, table: string, id: string, desc: boolean | null): SheetBody {
  const t = tableLayout(sheet, table)
  return { ...sheet, tables: { ...sheet.tables, [table]: { ...t, sorting: desc === null ? [] : [{ id, desc }] } } }
}

/** Moves column `from` to just before column `to` in one table's order (`all` = the table's ids as shown now). */
export function moveColumn(sheet: SheetBody, table: string, all: readonly string[], from: string, to: string): SheetBody {
  if (from === to) return sheet
  const ids = all.filter((id) => id !== from)
  const at = ids.indexOf(to)
  if (at < 0) return sheet
  ids.splice(at, 0, from)
  const t = tableLayout(sheet, table)
  return { ...sheet, tables: { ...sheet.tables, [table]: { ...t, order: ids } } }
}
