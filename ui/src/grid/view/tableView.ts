// A table as the scroller draws it: its shown columns across (with pinned ones and their spans), how a line's node gives
// each cell its value, text, colour and look (the user's format and the table's style rules), and its totals. Level
// tables read groups (LevelRow), the rows' table reads data rows.
import type { CSSProperties, ReactNode } from 'react'
import type { Value } from '@/grid/core/expr'
import type { LevelRow } from '@/grid/core/levels'
import { cellText, cellValue, joinColumns, rowDecimals, shownColumns, toneOf, type Col } from '../core/columns'
import { columnSpans, type ColumnSpans } from '../core/columnSpans'
import type { Node } from '../core/modes'
import { shownValue, type RowCell } from '../core/rowCell'
import { barStyle, rangeOf, scaleStyle, WHOLE_ROW, type CompiledRule, type Range } from '../core/styles'
import { BOLD, TONE_GROUND_CLASS, TONE_TEXT_CLASS, toneTextClass } from './look'

// a table's columns read either groups or rows; the table knows which and hands the right one
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type AnyCol = Col<any>

/** A cell's look beyond its colour: weight, word colours, bar, scale, rule tones. */
export type CellLook = { className?: string; style?: CSSProperties }
/** A row's look from the table's whole-row rules. */
export type RowLook = { ground?: string; text?: string }

/** A table's style rules (they change with the layout only, so the table stays the same object across live ticks). */
export type TableStyles = { rules: readonly CompiledRule[] }
export const NO_STYLES: TableStyles = { rules: [] }
/** The span of a table's barred or scaled columns over the lines shown (worked out per data, handed to the lines). */
export type Ranges = ReadonlyMap<string, Range>

export type TableView<T> = {
  index: number
  /** the sheet's key of this table's layout */
  key: string
  /** every column, shown or not, in the layout's order (a phone's too; the column menu lists the hidden ones) */
  all: readonly AnyCol[]
  /** the shown columns, pinned first; a joined column is drawn inside its host's cell (the host carries it in `joined`) */
  cols: readonly AnyCol[]
  /** on a phone: the columns it would show if each had something to show (`cols` holds those that do, at their widths) */
  candidates?: readonly AnyCol[]
  spans: ColumnSpans
  /** a cell's value */
  value: (n: Node<T>, c: AnyCol) => Value
  /** a cell's text as shown */
  text: (n: Node<T>, c: AnyCol, v: Value) => string
  /** a cell's colour class (gain / loss, live, zero) */
  tone: (c: AnyCol, v: Value) => string
  /** a cell's look from the user's format and the style rules (null: none); bars and scales measure against `ranges` */
  look: (n: Node<T>, c: AnyCol, v: Value, ranges?: Ranges) => CellLook | null
  /** a row's look from the whole-row rules (null: none) */
  rowLook: (n: Node<T>) => RowLook | null
  /** a column's own drawing of a cell, when the page gives one */
  custom: (n: Node<T>, c: AnyCol, v: Value, text: string) => ReactNode | undefined
  /** the totals line of a band of this table under `owner` (by column id) */
  foot: (owner: LevelRow<T>) => Record<string, Value>
  sort: { id: string; desc: boolean } | undefined
}

/** A line on screen: what it shows and the table it belongs to (by index). */
export type ShownLine<T> = { table: number; node: Node<T> }

/** The span of each table's barred or scaled columns over the lines on screen, by the table's index (none: no such column). */
export function rangesOf<T>(tables: readonly TableView<T>[], lines: Iterable<ShownLine<T>>): (Ranges | undefined)[] {
  const scaled = tables.map((t) => t.all.filter((c) => c.format?.bar || c.format?.scale))
  if (!scaled.some((cols) => cols.length)) return tables.map(() => undefined)
  const values = scaled.map((cols) => cols.map((): Value[] => []))
  for (const { table, node } of lines) for (const [k, c] of (scaled[table] ?? []).entries()) values[table]?.[k]?.push(tables[table]!.value(node, c))
  return scaled.map((cols, t) => {
    if (!cols.length) return undefined
    const out = new Map<string, Range>()
    for (const [k, c] of cols.entries()) {
      const r = rangeOf(values[t]![k]!)
      if (r) out.set(c.id, r)
    }
    return out
  })
}

type Reader<T> = Pick<TableView<T>, 'value' | 'text' | 'custom' | 'foot'>

/** A table's columns as a phone shows them, in place of the layout's own. */
export type PhoneCols = { cols: readonly AnyCol[]; candidates: readonly AnyCol[] }

function build<T>(index: number, key: string, all: readonly AnyCol[], sort: TableView<T>['sort'], styles: TableStyles, read: Reader<T>, phone?: PhoneCols): TableView<T> {
  const cols = phone?.cols ?? joinColumns(shownColumns(all))
  const byId = new Map(all.map((c) => [c.id, c]))
  const cellRules = styles.rules.filter((r) => r.column !== WHOLE_ROW)
  const rowRules = styles.rules.filter((r) => r.column === WHOLE_ROW)
  const getter = (n: Node<T>) => (field: string) => {
    const c = byId.get(field)
    return c ? read.value(n, c) : null
  }
  const look = (n: Node<T>, c: AnyCol, v: Value, ranges?: Ranges): CellLook | null => {
    const f = c.format
    const mine = cellRules.length ? cellRules.filter((r) => r.column === c.id) : cellRules
    if (!c.bold && !f?.values && !f?.bar && !f?.scale && !mine.length) return null
    const classes: string[] = []
    let style: CSSProperties | undefined
    if (c.bold) classes.push(BOLD)
    if (f?.values && typeof v === 'string' && f.values[v]) classes.push(TONE_TEXT_CLASS[f.values[v]])
    if (f?.bar) style = barStyle(f.bar, v, ranges?.get(c.id) ?? null)
    if (f?.scale) style = { ...style, ...scaleStyle(f.scale, v, ranges?.get(c.id) ?? null) }
    if (mine.length) {
      const get = getter(n)
      for (const r of mine) {
        if (!r.test(get)) continue
        if (r.text) classes.push(TONE_TEXT_CLASS[r.text])
        if (r.ground) classes.push(TONE_GROUND_CLASS[r.ground])
        if (r.bold) classes.push(BOLD)
      }
    }
    return classes.length || style ? { className: classes.join(' '), style } : null
  }
  const rowLook = (n: Node<T>): RowLook | null => {
    if (!rowRules.length) return null
    const get = getter(n)
    let ground: string | undefined
    let text: string | undefined
    for (const r of rowRules) {
      if (!r.test(get)) continue
      if (r.ground) ground = TONE_GROUND_CLASS[r.ground]
      if (r.text) text = TONE_TEXT_CLASS[r.text]
    }
    return ground || text ? { ground, text } : null
  }
  return {
    index,
    key,
    all,
    cols,
    candidates: phone?.candidates,
    spans: columnSpans(
      cols.map((c) => c.width),
      cols.filter((c) => c.pinned).length,
    ),
    sort,
    tone: (c, v) => toneTextClass(toneOf(c, v)),
    look,
    rowLook,
    ...read,
  }
}

/** A level's table: its lines are groups (`_cell` is the rows' table's: both are built through one call). */
export function levelTableView<T>(index: number, key: string, all: readonly AnyCol[], sort: TableView<T>['sort'], styles: TableStyles = NO_STYLES, phone?: PhoneCols, _cell?: RowCell<T>): TableView<T> {
  const read: Reader<T> = {
    value: (n, c) => (n.level ? cellValue(c, n.level) : null),
    text: (_n, c, v) => cellText(c, v),
    custom: (n, c, v, text) => (n.level && c.source.render ? c.source.render(n.level, { value: v ?? null, text, colour: c.colour }) : undefined),
    foot: (owner) => {
      const out: Record<string, Value> = {}
      for (const c of all) if (c.adds) out[c.id] = cellValue(c, owner)
      return out
    },
  }
  return build<T>(index, key, all, sort, styles, read, phone)
}

/** The rows' table: its lines are data rows. */
export function rowsTableView<T>(index: number, key: string, all: readonly AnyCol[], sort: TableView<T>['sort'], styles: TableStyles = NO_STYLES, phone?: PhoneCols, cell?: RowCell<T>): TableView<T> {
  const instead = (n: Node<T>, c: AnyCol) => (n.row === undefined ? undefined : cell?.(n.row, c as Col<T>))
  const read: Reader<T> = {
    value: (n, c) => (n.row === undefined ? null : shownValue(c as Col<T>, n.row, cell)),
    text: (n, c, v) => cellText(c, v, n.row !== undefined ? rowDecimals(c, n.row) : c.decimals),
    custom: (n, c, v, text) => (n.row !== undefined && c.source.render && instead(n, c) === undefined ? c.source.render(n.row, { value: v ?? null, text, colour: c.colour }) : undefined),
    foot: (owner) => {
      const out: Record<string, Value> = {}
      for (const c of all) if (c.adds) out[c.id] = owner.sums[c.id] ?? null
      return out
    },
  }
  return build<T>(index, key, all, sort, styles, read, phone)
}
