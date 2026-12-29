// Layouts as files: one layout or every layout of a grid written to a file, and a file read back as layouts of this
// grid. A file names its grid; a layout for another grid is read too, keeping the columns this grid has. What a file
// holds is told in words before anything is added (never shown as the file's text), with what this grid could not take.
import { PRODUCT } from '@/lib/brand'
import { conditionCount } from '@/lib/filters'
import { exportStamp } from './exportFile'
import { ROWS_TABLE, type SheetBody, type SubMode } from './sheet'

export const VIEW_FILE_KIND = 'grid-layouts'
export const VIEW_FILE_VERSION = 1

export type ViewFile = { kind: typeof VIEW_FILE_KIND; version: number; grid: string; exported_at: string; views: { name: string; body: SheetBody }[] }

export function viewFile(grid: string, views: readonly { name: string; body: SheetBody }[], now: Date = new Date()): ViewFile {
  return { kind: VIEW_FILE_KIND, version: VIEW_FILE_VERSION, grid, exported_at: now.toISOString(), views: views.map((v) => ({ name: v.name, body: v.body })) }
}

/** `<Screen> layouts 20261211-1530.json` (one layout: its name instead of "layouts"). */
export function viewFileName(screen: string, views: readonly { name: string }[], now: Date = new Date()): string {
  const what = views.length === 1 ? views[0]!.name : 'layouts'
  return `${`${screen} ${what}`.replace(/[\\/:*?"<>|]+/g, '-').trim()} ${exportStamp(now)}.json`
}

export type ReadView = { name: string; body: SheetBody; notes: string[] }
export type ReadFile = { views: ReadView[]; grid: string; otherGrid: boolean } | { error: string }

const isRecord = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v)

/** Column ids a stored table layout names, in its order, columns and sort. */
function namedColumns(t: unknown): string[] {
  if (!isRecord(t)) return []
  const ids = new Set<string>()
  if (Array.isArray(t.order)) for (const x of t.order) if (typeof x === 'string') ids.add(x)
  if (Array.isArray(t.columns)) for (const c of t.columns) if (isRecord(c) && typeof c.id === 'string') ids.add(c.id)
  return [...ids]
}

/** The captions of a layout's own formula columns, by id. */
const formulaCaptions = (body: SheetBody) => new Map((body.formulas ?? []).map((f) => [f.id, f.caption]))

/**
 * Reads a layouts file for grid `grid`: each layout brought into shape for this grid (`sanitize`), with notes in words for
 * what it named that this grid does not have (levels, columns of the rows' table). The layout's own formula columns come
 * with it, so they are never among those.
 */
export function readViewFile(text: string, grid: string, sanitize: (raw: unknown) => SheetBody, knownColumn: (id: string) => boolean, captionOf: (id: string) => string): ReadFile {
  let raw: unknown
  try {
    raw = JSON.parse(text)
  } catch {
    return { error: 'This file is not a layouts file (it could not be read).' }
  }
  if (!isRecord(raw) || raw.kind !== VIEW_FILE_KIND || !Array.isArray(raw.views)) return { error: 'This file is not a layouts file of the grid.' }
  if (typeof raw.version !== 'number' || raw.version > VIEW_FILE_VERSION) return { error: `This file comes from a newer ${PRODUCT}. Update first.` }
  const views: ReadView[] = []
  for (const v of raw.views) {
    if (!isRecord(v) || typeof v.name !== 'string' || !isRecord(v.body)) continue
    const body = sanitize(v.body)
    const notes: string[] = []
    const levels = Array.isArray(v.body.levels) ? v.body.levels.filter((x): x is string => typeof x === 'string') : []
    const lostLevels = levels.filter((x) => !body.levels.includes(x))
    if (lostLevels.length) notes.push(`Levels this screen does not have were left out: ${lostLevels.join(', ')}.`)
    const tables = isRecord(v.body.tables) ? v.body.tables : {}
    const own = formulaCaptions(body)
    const lost = namedColumns(tables[ROWS_TABLE]).filter((id) => !knownColumn(id) && !own.has(id))
    if (lost.length) notes.push(`${lost.length === 1 ? 'A column' : `${lost.length} columns`} this screen does not have ${lost.length === 1 ? 'was' : 'were'} left out: ${lost.map(captionOf).join(', ')}.`)
    views.push({ name: v.name.trim().slice(0, 80) || 'Imported layout', body, notes })
  }
  if (!views.length) return { error: 'The file holds no layout.' }
  const fileGrid = typeof raw.grid === 'string' ? raw.grid : grid
  return { views, grid: fileGrid, otherGrid: fileGrid !== grid }
}

const SUB_WORDS: Record<SubMode, string> = { bands: 'bands', boxes: 'sub tables' }

/**
 * What a layout holds, in words, a line each (the review before an import). `shownCount` counts the screen's own columns
 * a table shows; the layout's formula columns are counted and named here, from the layout itself.
 */
export function describeView(body: SheetBody, captionOf: (id: string) => string, shownCount: (table: string) => number): string[] {
  const formulas = formulaCaptions(body)
  const name = (id: string) => formulas.get(id) ?? captionOf(id)
  const out: string[] = []
  out.push(body.levels.length ? `Levels ${body.levels.map(name).join(' › ')}, shown as ${SUB_WORDS[body.sub]}` : 'No levels: one table of rows')
  const rows = body.tables[ROWS_TABLE]
  const formulasShown = [...formulas.keys()].filter((id) => rows?.columns?.find((c) => c.id === id)?.visible !== false).length
  const parts = [`${shownCount(ROWS_TABLE) + formulasShown} columns shown`]
  const sort = rows?.sorting?.[0]
  if (sort) parts.push(`sorted by ${name(sort.id)}, ${sort.desc ? 'largest first' : 'smallest first'}`)
  const n = rows?.filter ? conditionCount(rows.filter) : 0
  if (n) parts.push(n === 1 ? '1 filter' : `${n} filters`)
  const formats = (rows?.columns ?? []).filter((c) => c.format).length
  if (formats) parts.push(formats === 1 ? '1 column formatted' : `${formats} columns formatted`)
  const rules = rows?.rules?.length ?? 0
  if (rules) parts.push(rules === 1 ? '1 style rule' : `${rules} style rules`)
  out.push(`Rows: ${parts.join(', ')}`)
  if (formulas.size) out.push(`Formula columns: ${[...formulas.values()].join(', ')}`)
  for (const id of body.levels) {
    const t = body.tables[`level.${id}`]
    if (!t) continue
    const bits: string[] = []
    if (t.sorting?.[0]) bits.push(`sorted by ${t.sorting[0].id === 'key' ? name(id) : name(t.sorting[0].id)}`)
    if (t.filter) bits.push(`${conditionCount(t.filter)} filters`)
    if (t.columns?.some((c) => c.visible === false)) bits.push(`${t.columns.filter((c) => c.visible === false).length} columns hidden`)
    if (bits.length) out.push(`${name(id)} table: ${bits.join(', ')}`)
  }
  return out
}
