// The columns' widths on a phone, found from what the tables show: their lines, totals and captions. They only grow
// while a table keeps its columns, so nothing moves with every tick; another layout, unit or text size starts anew.
//
// A tick changes a few rows of thousands, so a line (and the totals of a sub-table) is read once and again only when it
// is another object (the totals also when their table draws more columns), what counts of it is kept per column (the
// smallest and largest figure, the widest words), and a table is worked out again only when one of those grew.
import { useMemo, useState } from 'react'
import type { Value } from '@/grid/core/expr'
import type { BandItem } from './core/bands'
import { cellColumns } from './core/columns'
import type { Node } from './core/modes'
import { BLANK } from './core/numberFormat'
import { captionWidth, columnWidth, grown, joinedWidth, MARKED_ROOM, nameColumnWidth, nameWidth, TRIANGLE_ROOM, widestFigures, wordsWidth, type KnownWidths, type PhoneMeasure } from './core/phoneWidths'
import { ROWS_TABLE } from './core/sheet'
import { totalsText } from './core/totals'
import type { GridModel } from './useGridModel'
import { RAIL_PX } from './view/look'
import { PHONE_INDENT } from './view/phone/look'
import { nameParts } from './view/phone/pinned'
import type { AnyCol, TableView } from './view/tableView'

export type PhoneWidths = ReadonlyMap<string, KnownWidths<AnyCol>>
export const NO_WIDTHS: PhoneWidths = new Map()

type Model<T> = Pick<GridModel<T>, 'tables' | 'items' | 'totals' | 'footOf' | 'headTable' | 'namesOf' | 'markOfNode' | 'filters'>

/** What a column has shown so far: the smallest and largest figure, the px of its widest words. */
class Shown {
  private readonly spans = new Map<string, [number, number]>()
  private readonly texts = new Map<string, number>()
  private readonly measured = new Map<string, Set<string>>()

  /** Takes a figure in; true when the column's span grew. */
  figure(col: string, v: number): boolean {
    const s = this.spans.get(col)
    if (!s) this.spans.set(col, [v, v])
    else if (v < s[0]) s[0] = v
    else if (v > s[1]) s[1] = v
    else return false
    return true
  }

  /**
   * Takes a text in, measured the first time the column shows it; true when it is the column's widest. A figure's digits
   * are drawn one width, so a figure's texts are kept by where their digits stand, not one by one: the prices that tick
   * by all day add none.
   */
  text(col: string, text: string, figure: boolean, width: (text: string) => number): boolean {
    const key = figure ? text.replace(/\d/g, '0') : text
    let seen = this.measured.get(col)
    if (!seen) this.measured.set(col, (seen = new Set()))
    if (seen.has(key)) return false
    seen.add(key)
    const px = width(key)
    if (px <= (this.texts.get(col) ?? 0)) return false
    this.texts.set(col, px)
    return true
  }

  /** px of the widest thing the column has shown (none: nothing yet). */
  widest(c: AnyCol, width: (v: number) => number): number | undefined {
    const s = this.spans.get(c.id)
    const t = this.texts.get(c.id)
    return s ? Math.max(t ?? 0, ...widestFigures(s[0], s[1], c.number.unit, c.number.decimals).map(width)) : t
  }
}

/** What has been read of one table, for its columns and the measures. */
type Read = {
  of: readonly AnyCol[]
  by: PhoneMeasure
  captions: ReadonlyMap<string, number>
  /**
   * the rows and groups read; the groups whose sub-table's totals were, with how many columns the table drew then; the
   * lines whose names were
   */
  lines: WeakSet<object>
  feet: WeakMap<object, number>
  named: Set<string>
  cells: Shown
  totals: Shown
  /** px of the widest name, with what stands before it (a triangle, a mark) */
  names: number
  /** the widths all that asks for (none: something grew since) */
  need: ReadonlyMap<string, number> | null
}

/** The group a sub-table's line is under. */
function ownerOf<T>(items: readonly BandItem<Node<T>>[], it: BandItem<Node<T>>): object | undefined {
  const title = items[it.band]
  const owner = title?.kind === 'title' ? items[title.owner] : undefined
  return owner?.kind === 'row' ? owner.row.level : undefined
}

export class PhoneRuler<T> {
  private readonly reads = new Map<string, Read>()

  /** The widths grown to what the tables show now (the same map when nothing grew). */
  widths(known: PhoneWidths, model: Model<T>, by: PhoneMeasure, textPx: number): PhoneWidths {
    const { tables } = model
    const reads = tables.map((t) => this.readOf(t, by))
    for (const [i, it] of model.items.entries()) {
      const r = reads[it.table]
      const t = tables[it.table]
      if (!r || !t) continue
      if (it.kind === 'row') this.readLine(r, t, it, model, textPx)
      else if (it.kind === 'foot' && it.rows.length > 1) {
        // a band's totals hold the table's own kind of total (Min, Count …) only for the columns it draws, and a column is
        // drawn once it has a width: read them again when it draws more (its columns only ever come in, so their count
        // tells)
        const owner = ownerOf(model.items, it)
        if (!owner || (r.feet.get(owner) ?? 0) >= t.cols.length) continue
        r.feet.set(owner, t.cols.length)
        this.readTotals(r, t, model.footOf(i), t.cols)
      }
    }
    const head = tables[model.headTable]
    const top = reads[model.headTable]
    if (head && top) for (const f of model.totals) this.readTotals(top, head, f.values)

    const had = tables.map((t) => {
      const k = known.get(t.key)
      return k && k.of === t.candidates && k.by === by ? k.widths : undefined
    })
    const need = this.aligned(tables, tables.map((t, i) => this.needOf(reads[i], t, textPx)), had)
    let out: Map<string, KnownWidths<AnyCol>> | null = null
    for (const [i, t] of tables.entries()) {
      const n = need[i]
      if (!n || !t.candidates) continue
      const widths = grown(had[i] ?? new Map(), n)
      if (widths !== had[i]) (out ??= new Map(known)).set(t.key, { of: t.candidates, by, widths })
    }
    return out ?? known
  }

  /** The table's record, begun anew when its columns or the measures are others. */
  private readOf(t: TableView<T>, by: PhoneMeasure): Read | undefined {
    const of = t.candidates
    if (!of?.length) return undefined
    const r = this.reads.get(t.key)
    if (r && r.of === of && r.by === by) return r
    // beside a caption: its sort arrow, the funnel of a column that filters, and the edge a finger drags its width by
    const marks = (c: AnyCol) => {
      const own = cellColumns(c)
      return (own.some((x) => x.id === t.sort?.id) ? 1 : 0) + (own.some((x) => !x.locked && !!x.source.value) ? 1 : 0) + 1
    }
    const captions = new Map(of.map((c) => [c.id, captionWidth(c.caption, marks(c), by)]))
    const next: Read = { of, by, captions, lines: new WeakSet(), feet: new WeakMap(), named: new Set(), cells: new Shown(), totals: new Shown(), names: 0, need: null }
    this.reads.set(t.key, next)
    return next
  }

  private readLine(r: Read, t: TableView<T>, it: Extract<BandItem<Node<T>>, { kind: 'row' }>, model: Model<T>, textPx: number) {
    const n = it.row
    const o = (n.level ?? n.row) as object | undefined
    if (!o || r.lines.has(o)) return
    r.lines.add(o)
    // a line keeps its name whatever its figures do; only a mark may come to stand before it
    const marked = !!model.markOfNode(n)
    const key = marked ? `!${it.key}` : it.key
    if (!r.named.has(key)) {
      r.named.add(key)
      const [own = '', ...more] = nameParts(t, n, model.namesOf).map((x) => x.text)
      const before = (it.canOpen ? TRIANGLE_ROOM : 0) + (marked ? MARKED_ROOM : 0)
      const px = before + nameWidth(own, more.join(' · '), textPx, r.by)
      if (px > r.names) {
        r.names = px
        r.need = null
      }
    }
    for (let i = 1; i < r.of.length; i++) if (readCell(r, t, n, r.of[i]!, textPx)) r.need = null
  }

  /** Takes a totals line into the record, of the columns `cols` (all the table may show unless named). */
  private readTotals(r: Read, t: TableView<T>, values: Record<string, Value> | undefined, cols: readonly AnyCol[] = r.of) {
    if (!values) return
    for (const c of cols) {
      const v = values[c.id]
      if (v === null || v === undefined || v === '') continue
      // a sum reads as the column's figures do; a count or an average carries its word
      if (c.summary === 'sum' && typeof v === 'number') {
        if (r.totals.figure(c.id, v)) r.need = null
        continue
      }
      const { word, text } = totalsText(c.summary, v, (x) => t.text({ i: 0 }, c, x))
      if (r.totals.text(c.id, `${word ?? ''} ${text}`, c.figure, () => r.by.total(text, c.figure) + (word ? r.by.cell(`${word} `, false) : 0))) r.need = null
    }
  }

  /** The widths a table asks for: only of the columns that show something (none before its first line). */
  private needOf(r: Read | undefined, t: TableView<T>, textPx: number): ReadonlyMap<string, number> | undefined {
    if (!r?.names) return undefined
    if (r.need) return r.need
    const out = new Map<string, number>()
    const { by } = r
    for (const [i, c] of r.of.entries()) {
      const caption = r.captions.get(c.id) ?? 0
      if (i === 0) {
        out.set(c.id, nameColumnWidth(r.names, caption, textPx))
        continue
      }
      const cells = r.cells.widest(c, (v) => by.cell(t.text({ i: 0 }, c, v), true))
      if (cells === undefined) continue
      const totals = r.totals.widest(c, (v) => by.total(t.text({ i: 0 }, c, v), true)) ?? 0
      out.set(c.id, columnWidth({ caption, cells, totals, changing: !!c.changes, drawn: !!c.source.render }, textPx, by))
    }
    return (r.need = out)
  }

  /**
   * The levels' tables mostly hold the same columns: a column is made as wide in each, and the one that names the line
   * narrower by what its table stands in, so the figures stand under one another all the way down.
   */
  private aligned(tables: readonly TableView<T>[], need: readonly (ReadonlyMap<string, number> | undefined)[], had: readonly (ReadonlyMap<string, number> | undefined)[]): (ReadonlyMap<string, number> | undefined)[] {
    const levels = tables.flatMap((t, i) => (t.key !== ROWS_TABLE && need[i] ? [i] : []))
    if (levels.length < 2) return [...need]
    // a sub-table stands in by its step and the rule at its left edge
    const step = (i: number) => (i ? i * PHONE_INDENT + RAIL_PX : 0)
    const widest = new Map<string, number>()
    let names = 0
    for (const i of levels)
      for (const of of [need[i], had[i]])
        for (const [id, w] of of ?? [])
          if (id === tables[i]!.candidates?.[0]?.id) names = Math.max(names, w + step(i))
          else widest.set(id, Math.max(widest.get(id) ?? 0, w))
    return need.map((n, i) => {
      if (!levels.includes(i)) return n
      const all = new Map<string, number>()
      for (const [k, c] of tables[i]!.candidates!.entries()) {
        const w = k === 0 ? names - step(i) : widest.get(c.id)
        if (w !== undefined) all.set(c.id, w)
      }
      return all
    })
  }
}

/**
 * Takes one cell into the record: a figure alone by its value, else what the cell draws by its width. True when the
 * column now needs more.
 */
function readCell<T>(r: Read, t: TableView<T>, n: Node<T>, c: AnyCol, textPx: number): boolean {
  if (!c.joined?.length) {
    const v = t.value(n, c)
    if (v === null || v === undefined || v === '') return false
    if (c.figure && typeof v === 'number' && !c.source.rowDecimals) return r.cells.figure(c.id, v)
  }
  // the columns drawn inside a cell show whatever its own value: it says something while any of them does, and a dash
  // standing for nothing is drawn beside the rest
  const texts = cellColumns(c).map((x) => t.text(n, x, t.value(n, x)))
  if (!texts.some((x) => x !== '' && x !== BLANK)) return false
  // a figure's cell has one line, never cut: room for each of them beside its own
  if (c.figure && c.joined?.length) return r.cells.text(c.id, texts.join('\u0001'), true, () => joinedWidth(texts, r.by))
  const text = texts.filter((x) => x !== '').join(' ')
  return r.cells.text(c.id, text, c.figure, (s) => (c.figure ? r.by.cell(s, true) : wordsWidth(s, textPx, r.by)))
}

/** The widths grown to what the tables show now; `on`: a phone (else they stay as they are). */
export function usePhoneWidths<T>(known: PhoneWidths, model: GridModel<T>, by: PhoneMeasure, textPx: number, on: boolean): PhoneWidths {
  const [ruler] = useState(() => new PhoneRuler<T>())
  const { tables, items, totals, footOf, headTable, namesOf, markOfNode, filters } = model
  return useMemo(
    () => (on ? ruler.widths(known, { tables, items, totals, footOf, headTable, namesOf, markOfNode, filters }, by, textPx) : known),
    [on, ruler, known, tables, items, totals, footOf, headTable, namesOf, markOfNode, filters, by, textPx],
  )
}
