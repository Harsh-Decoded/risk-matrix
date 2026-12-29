// A table's columns as one sheet shows them: the schema (the page's columns) with the table's layout applied (order,
// shown or hidden, width, pinned, footer summary, the user's format), and what each column needs to draw a cell: its
// kind, sign, number format, colour, alignment, and how its changes show.
import type { GridColumn, GridKind } from './gridColumn'
import { toNumber, type Value } from './expr'
import type { FooterSummary } from './gridColumn'
import { fmtDate } from '@/lib/format'
import type { ChangeEffect } from './flashes'
import { BLANK, clampDecimals, DEFAULT_NUMBER_FORMAT, numberFormatter, type NumberFormat, type Unit } from './numberFormat'
import type { TableLayout } from './sheet'
import type { ChangeTone, ColumnFormat, Tone } from './styles'

/** How a changed figure shows: for a moment or until the next change, and its colour each way. */
export type ChangeLook = { effect: Exclude<ChangeEffect, 'off'>; up: ChangeTone; down: ChangeTone }

export type Col<R> = {
  id: string
  /** the caption as shown (the unit in words when the figures are shown in lakhs or crores) */
  caption: string
  /** the schema's own caption */
  header: string
  kind: GridKind
  width: number
  visible: boolean
  pinned: boolean
  /** drawn as figures: mono, right-aligned (numbers, counts, ids) */
  figure: boolean
  /** a figure that adds up (footer Sum by default) */
  adds: boolean
  summary: FooterSummary
  /** gain green / loss red by sign */
  colour: 'pnl' | null
  /** a market-moving figure in the primary colour */
  live: boolean
  /** how its changes show (null: they do not) */
  changes: ChangeLook | null
  decimals: number
  /** how figures read (decimals per row may still rise for a finer tick size) */
  number: NumberFormat
  /** the alignment class the user picked (empty: the kind's own) */
  align: string
  bold: boolean
  /** the user's format, for its bar, scale and word colours */
  format: ColumnFormat | undefined
  /** always shown, never arranged (selection or action columns) */
  locked: 'start' | 'end' | null
  /** a user's formula column (its header carries the "fx" mark) */
  formula: boolean
  /** drawn inside another column's cell: the host its schema names, else the shown column before it */
  join: boolean
  /** the columns drawn inside this one's cell after its own value (set by `joinColumns`) */
  joined?: readonly Col<R>[]
  source: GridColumn<R>
}

/** The words a column's header shows: its caption, after the mark of a formula column. */
export const headText = (c: Pick<Col<never>, 'caption' | 'formula'>) => (c.formula ? `fx ${c.caption}` : c.caption)

export const DEFAULT_COLUMN_WIDTH = 120
const MIN_WIDTH = 40
const MAX_WIDTH = 1200
export const clampWidth = (w: number) => Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, Math.round(w)))

const isNumberKind = (k: GridKind) => k === 'number' || k === 'int'

/** What a column's changes do unless its format says otherwise: market-moving and gain / loss coloured figures flash. */
export const ownChange = <R>(c: GridColumn<R>): ChangeEffect => (isNumberKind(c.kind ?? 'text') && (!!c.live || !!c.flashKey || c.colour === 'pnl') ? 'flash' : 'off')
const UNIT_WORDS: Record<string, string> = { thousands: 'in thousands', lakhs: 'in lakhs', crores: 'in crores' }
const ALIGN: Record<string, string> = { left: 'text-left', center: 'text-center', right: 'text-right' }

/**
 * The decimals a column's figures show: those picked, else its own. A unit that divides the figures (thousands, lakhs,
 * crores, short) keeps two at least unless others are picked (12.35 L, not 12); counts in rupees show none.
 */
export function shownDecimals(kind: GridKind, unit: Unit, own: number | undefined, picked: number | undefined): number {
  const scaled = unit !== 'rupees'
  return kind === 'int' && !scaled ? 0 : clampDecimals(picked ?? (scaled ? Math.max(2, own ?? 2) : (own ?? 2)))
}

/**
 * The table's columns in display order (locked start, pinned, the rest, locked end), every one, shown or not. `money` is
 * the unit money columns show in when their own format names none.
 */
export function resolveColumns<R>(schema: readonly GridColumn<R>[], layout: TableLayout, money?: Unit): Col<R>[] {
  const prefs = new Map((layout.columns ?? []).map((c) => [c.id, c]))
  const byId = new Map(schema.map((c) => [c.id, c]))
  const arranged = schema.filter((c) => !c.locked)
  const listed = (layout.order ?? []).filter((id) => byId.has(id) && !byId.get(id)?.locked)
  const seen = new Set(listed)
  const ordered = [...listed.map((id) => byId.get(id)!), ...arranged.filter((c) => !seen.has(c.id))]
  const col = (c: GridColumn<R>): Col<R> => {
    const p = prefs.get(c.id)
    const f = p?.format
    const kind = c.kind ?? 'text'
    const figure = isNumberKind(kind) || kind === 'id'
    const adds = isNumberKind(kind) && c.summary !== 'none' && !c.largest
    const unit = f?.unit ?? (c.money && money ? money : 'rupees')
    const decimals = shownDecimals(kind, unit, c.decimals, f?.decimals)
    const number: NumberFormat = {
      ...DEFAULT_NUMBER_FORMAT,
      decimals,
      unit,
      grouping: f?.grouping ?? 'indian',
      negative: f?.negative ?? 'minus',
      zero: f?.zero ?? 'zero',
      plus: f?.plus ?? false,
    }
    const mode = f?.colour ?? 'auto'
    const colour = mode === 'pnl' ? 'pnl' : mode === 'auto' ? (c.colour ?? null) : null
    const unitWords = isNumberKind(kind) ? UNIT_WORDS[number.unit] : undefined
    const effect = isNumberKind(kind) ? (f?.changes?.effect ?? ownChange(c)) : 'off'
    return {
      id: c.id,
      caption: unitWords ? `${c.header} ${unitWords}` : c.header,
      header: c.header,
      kind,
      width: p?.width ?? c.width ?? DEFAULT_COLUMN_WIDTH,
      visible: c.locked ? true : (p?.visible ?? !c.defaultHidden),
      pinned: c.locked === 'start' || (p?.pinned ?? !!c.frozen),
      figure,
      adds,
      summary: p?.summary ?? c.summary ?? (c.largest ? 'max' : adds ? 'sum' : 'none'),
      colour,
      live: mode === 'live' || (mode === 'auto' && !!c.live && !c.colour),
      changes: effect === 'off' ? null : { effect, up: f?.changes?.up ?? 'gain', down: f?.changes?.down ?? 'loss' },
      decimals,
      number,
      align: ALIGN[f?.align ?? ''] ?? '',
      bold: !!f?.bold,
      format: f,
      locked: c.locked ?? null,
      formula: !!(c as { formula?: boolean }).formula,
      join: p?.join ?? (!!c.joinPrevious || !!c.joinWith),
      source: c,
    }
  }
  const start = schema.filter((c) => c.locked === 'start').map(col)
  const end = schema.filter((c) => c.locked === 'end').map(col)
  const middle = ordered.map(col)
  // pinned columns lead (in their order), so they stay at the left while the rest scroll
  return [...start, ...middle.filter((c) => c.pinned), ...middle.filter((c) => !c.pinned), ...end]
}

/** The columns a table shows. */
export const shownColumns = <R>(cols: readonly Col<R>[]) => cols.filter((c) => c.visible)

/** The columns a cell shows: its own, then those drawn inside it. */
export const cellColumns = <R>(c: Col<R>): readonly Col<R>[] => (c.joined?.length ? [c, ...c.joined] : [c])

const withJoined = <R>(host: Col<R>, c: Col<R>): Col<R> => ({ ...host, width: host.width + c.width, joined: [...(host.joined ?? []), c] })

/**
 * Joined columns: a shown column marked `join` is drawn inside its host's cell instead of a cell of its own (the client
 * code, then the name in grey). The host is the column its schema names, wherever the layout puts it, else the shown
 * column before it; the shared cell is as wide as the columns it holds. Sorting, filters and exports still see both
 * columns, only the cells change. A joined column with no host (the first one, after a locked one, or a named host that
 * is hidden) keeps its own cell.
 */
export function joinColumns<R>(shown: readonly Col<R>[]): Col<R>[] {
  if (!shown.some((c) => c.join)) return shown as Col<R>[]
  const ids = new Set(shown.map((c) => c.id))
  const named = (c: Col<R>) => {
    const h = c.join ? c.source.joinWith : undefined
    return h && h !== c.id && ids.has(h) ? h : undefined
  }
  const out: Col<R>[] = []
  const later: Col<R>[] = []
  for (const c of shown) {
    if (named(c)) {
      later.push(c)
      continue
    }
    const host = out[out.length - 1]
    if (c.join && !c.source.joinWith && !c.locked && host && !host.locked) out[out.length - 1] = withJoined(host, c)
    else out.push(c)
  }
  for (const c of later) {
    const i = out.findIndex((h) => h.id === named(c))
    const host = out[i]
    if (host && !host.locked) out[i] = withJoined(host, c)
    else out.push(c)
  }
  return out
}

/** A cell's value as the grid compares and adds it: numbers, text as written, nothing as null. */
export function cellValue<R>(c: Col<R>, row: R): Value {
  const v = c.source.value?.(row)
  if (v === null || v === undefined) return null
  if (isNumberKind(c.kind) || c.kind === 'id') {
    return toNumber(v)
  }
  return typeof v === 'string' ? v : String(v)
}

/** The decimals a row's figure shows: the column's, or more where the row's own tick size needs them. */
export function rowDecimals<R>(c: Col<R>, row: R): number {
  const d = c.source.rowDecimals?.(row)
  return d === undefined ? c.decimals : clampDecimals(Math.max(c.decimals, d))
}

/** A value as the cell shows it, in the column's number format. */
export function cellText<R>(c: Pick<Col<R>, 'kind' | 'number' | 'decimals'>, v: Value, decimals = c.decimals): string {
  if (v === null || v === undefined || v === '') return v === '' ? '' : BLANK
  if (c.kind === 'date') return typeof v === 'string' ? fmtDate(v) : String(v)
  if (c.kind === 'id' || c.kind === 'text' || typeof v !== 'number') return String(v)
  return numberFormatter(decimals === c.number.decimals ? c.number : { ...c.number, decimals })(v)
}

/**
 * The tone of a value under its column's colour rule: gain or loss by sign, a zero figure muted, a live figure the
 * accent; none for words or a plain figure. The view draws the tone (view/look.ts).
 */
export function toneOf(c: Pick<Col<unknown>, 'colour' | 'live' | 'kind'>, v: Value): Tone | undefined {
  if (typeof v !== 'number') return undefined
  if (c.colour === 'pnl') return v > 0 ? 'gain' : v < 0 ? 'loss' : 'muted'
  if (isNumberKind(c.kind) && v === 0) return 'muted'
  return c.live ? 'accent' : undefined
}
