// The grid's moving looks as style rules: the cursor's crosshair, the lit column of an open menu, the selected block and
// the live-change colours. One small style sheet per grid is rewritten when they change, so moving the cursor or
// flashing a figure restyles a few cells without drawing any row again. Every colour is a theme colour mixed onto the
// ground, so a new theme needs nothing here.
import { CHANGE_TONES, TONE_COLOUR } from './styles'

/** A value in a quoted attribute selector: quotes, backslashes and control characters escaped. */
export function attr(value: string): string {
  let out = ''
  for (const ch of value) {
    const code = ch.codePointAt(0) ?? 0
    if (ch === '"' || ch === '\\') out += `\\${ch}`
    else if (code < 0x20 || code === 0x7f) out += `\\${code.toString(16)} `
    else out += ch
  }
  return `"${out}"`
}

const mix = (token: string, pct: number) => `color-mix(in oklab, var(--${token}) ${pct}%, transparent)`
/** an opaque light: the primary colour mixed onto the card, so the text over it keeps its own colour and nothing shows through */
const onCard = (pct: number) => `color-mix(in oklab, var(--primary) ${pct}%, var(--card))`
const fill = (colour: string) => `inset 0 0 0 100vmax ${colour}`

/** the cursor's row and column: light, so the text over them keeps its own colours */
const LIGHT = 10
/** a column whose menu is open */
const MENU = 12
/** the selected block */
const BLOCK = 18
/** a changed figure's colour, soft, under the text */
const CHANGE = 14

/** A column in one table and band ('' = the top table): the one whose menu is open. */
export type LitColumn = { table: number; band: string; col: string }
/** The cursor's cell: its row's key, and its column in its table and band. */
export type Crosshair = LitColumn & { row: string }

/**
 * The crosshair: the cursor's row and its column lit (`bands`; the column only inside the table and band the cursor is
 * in, so the same column in other bands stays plain), a bar under the column's caption, and a ring on the cell where
 * they cross (`cell`). `lit` lights a column while its menu is open. Lines of a selected block show the block, not the
 * row's or column's light.
 *
 * Every row and column rule has the same weight (five attribute parts); the cell's rule has it too and comes last, so
 * the cell always draws over the row and the column it sits in.
 */
export function crosshairRules(gid: string, x: Crosshair | null, lit: LitColumn | null): { bands: string; cell: string } {
  const g = `[data-grid=${attr(gid)}]`
  const bands: string[] = []
  // a column in the lanes of its table and band, in lines that are not part of a selected block (the totals lines are
  // lanes too), and its caption
  const column = (c: LitColumn, pct: number) => {
    const lane = `[data-b=${attr(c.band)}][data-t="${c.table}"]`
    bands.push(`${g} :not([data-sel])>${lane}>[data-c=${attr(c.col)}]{box-shadow:${fill(onCard(pct))}}`)
    bands.push(`${g} ${lane}>[data-hc=${attr(`${c.table}:${c.col}`)}]{box-shadow:inset 0 -2px 0 var(--primary)}`)
  }
  if (lit) column(lit, MENU)
  if (!x) return { bands: bands.join('\n'), cell: '' }
  column(x, LIGHT)
  bands.push(`${g} [data-k=${attr(x.row)}]:not([data-sel])>[data-t]>[data-c]{box-shadow:${fill(onCard(LIGHT))}}`)
  const cell = `${g} [data-k=${attr(x.row)}]>[data-b][data-t]>[data-c=${attr(x.col)}]{box-shadow:inset 0 0 0 2px var(--ring),${fill(onCard(LIGHT))}}`
  return { bands: bands.join('\n'), cell }
}

/** The selected block: the columns `cols` of the rows marked `data-sel` (rows mark themselves while they are in it). */
export function selectionRules(gid: string, table: number, cols: readonly string[]): string {
  if (!cols.length) return ''
  const g = `[data-grid=${attr(gid)}]`
  const sel = cols.map((c) => `${g} [data-sel]>[data-t="${table}"]>[data-c=${attr(c)}]`).join(',')
  return `${sel}{box-shadow:${fill(onCard(BLOCK))}}`
}

/** Every other row shaded: odd lines carry `data-odd`; a faint layer over whatever ground their cells have. */
export function stripeRules(gid: string): string {
  const shade = mix('foreground', 5)
  return `[data-grid=${attr(gid)}] [data-odd]>[data-t]>[data-c]{background-image:linear-gradient(${shade},${shade})}`
}

/**
 * Live-change colours: a cell that changed carries `data-fl` = the colour of its move (a tone) + a mark: 0 / 1 for a
 * flash of `ms` (the digit alternates so a new change restarts the animation), s for a colour kept until the next
 * change. The colour sits on a layer under the text.
 */
export function flashRules(gid: string, ms: number): string {
  const g = `[data-grid=${attr(gid)}]`
  const name = gid.replace(/[^a-zA-Z0-9_-]/g, '')
  return [
    `${g} [data-fl]{isolation:isolate}`,
    `${g} [data-fl]::before{content:"";position:absolute;inset:0;z-index:-1;pointer-events:none}`,
    ...CHANGE_TONES.map((t) => `${g} [data-fl^=${attr(`${t}-`)}]::before{background:${mix(TONE_COLOUR[t], CHANGE)}}`),
    `${g} [data-fl$="0"]::before{animation:g2f0${name} ${ms}ms ease-out forwards}`,
    `${g} [data-fl$="1"]::before{animation:g2f1${name} ${ms}ms ease-out forwards}`,
    `@keyframes g2f0${name}{from{opacity:1}to{opacity:0}}`,
    `@keyframes g2f1${name}{from{opacity:1}to{opacity:0}}`,
  ].join('\n')
}
