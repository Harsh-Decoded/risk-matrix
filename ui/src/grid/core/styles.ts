// How a column looks beyond its figures: the user's format of a column (its number format, colour, alignment, weight,
// a colour per word, a bar or a colour scale over its values, how it shows a change) and the style rules of a table (when a condition holds,
// a cell or the whole row takes a tone, a ground or bold). Tones are theme colours only, so every theme draws them; the
// class names that draw a tone are the view's (view/look.ts), the rules here name tones only.
import type { CSSProperties } from 'react'
import { arity, compileFilter, condProblem, isGroup, sanitizeFilter, type Cond, type FilterKind } from '@/lib/filters'
import type { ChangeEffect } from './flashes'
import type { Grouping, Negative, Unit, ZeroAs } from './numberFormat'

export const TONES = ['gain', 'loss', 'warn', 'info', 'accent', 'muted'] as const
export type Tone = (typeof TONES)[number]

/** The theme colour of each tone. */
export const TONE_COLOUR: Record<Tone, string> = { gain: 'success', loss: 'destructive', warn: 'warning', info: 'info', accent: 'primary', muted: 'muted-foreground' }
/** Each tone in a word. Info and accent are named by their job: their colour differs from theme to theme. */
export const TONE_WORDS: Record<Tone, string> = { gain: 'Green', loss: 'Red', warn: 'Amber', info: 'Info', accent: 'Accent', muted: 'Grey' }

export type Align = 'auto' | 'left' | 'center' | 'right'
export type ColourMode = 'auto' | 'pnl' | 'live' | 'none'
export type ScaleKind = 'gain-loss' | 'heat'

/** The colours a change may show in. */
export const CHANGE_TONES = ['gain', 'loss', 'info', 'warn', 'accent'] as const satisfies readonly Tone[]
export type ChangeTone = (typeof CHANGE_TONES)[number]
/** How a column's figures show a change: for a moment, until the next one or not at all, and in which colour each way. */
export type ChangeFormat = { effect?: ChangeEffect; up?: ChangeTone; down?: ChangeTone }

/** A user's format of one column; absent fields keep the column's own look. */
export type ColumnFormat = {
  decimals?: number
  unit?: Unit
  grouping?: Grouping
  negative?: Negative
  zero?: ZeroAs
  plus?: boolean
  colour?: ColourMode
  align?: Align
  bold?: boolean
  /** a bar under the figure, as long as the figure is against the largest in the table */
  bar?: Tone
  /** the ground follows the figure: green for gains and red for losses, or green to amber to red from low to high */
  scale?: ScaleKind
  /** words drawn in a tone (BUY green, SELL red) */
  values?: Record<string, Tone>
  changes?: ChangeFormat
}

/** A style rule of a table: when `when` holds for a row, `column`'s cell (or the whole row, `*`) takes the look. */
export type StyleRule = { id: string; column: string; when: Cond; text?: Tone; ground?: Tone; bold?: boolean }

export const WHOLE_ROW = '*'

const isChangeTone = (v: unknown): v is ChangeTone => typeof v === 'string' && (CHANGE_TONES as readonly string[]).includes(v)
const isTone = (v: unknown): v is Tone => typeof v === 'string' && (TONES as readonly string[]).includes(v)

/** A format read from a stored or imported layout: anything unknown is dropped. */
export function sanitizeFormat(v: unknown): ColumnFormat | undefined {
  if (!v || typeof v !== 'object') return undefined
  const f = v as Record<string, unknown>
  const out: ColumnFormat = {}
  if (typeof f.decimals === 'number' && Number.isFinite(f.decimals)) out.decimals = Math.min(8, Math.max(0, Math.trunc(f.decimals)))
  if (f.unit === 'rupees' || f.unit === 'thousands' || f.unit === 'lakhs' || f.unit === 'crores' || f.unit === 'short') out.unit = f.unit
  if (f.grouping === 'indian' || f.grouping === 'international' || f.grouping === 'none') out.grouping = f.grouping
  if (f.negative === 'minus' || f.negative === 'brackets') out.negative = f.negative
  if (f.zero === 'zero' || f.zero === 'dash' || f.zero === 'blank') out.zero = f.zero
  if (typeof f.plus === 'boolean') out.plus = f.plus
  if (f.colour === 'auto' || f.colour === 'pnl' || f.colour === 'live' || f.colour === 'none') out.colour = f.colour
  if (f.align === 'auto' || f.align === 'left' || f.align === 'center' || f.align === 'right') out.align = f.align
  if (typeof f.bold === 'boolean') out.bold = f.bold
  if (isTone(f.bar)) out.bar = f.bar
  if (f.scale === 'gain-loss' || f.scale === 'heat') out.scale = f.scale
  if (f.values && typeof f.values === 'object') {
    const values: Record<string, Tone> = {}
    for (const [k, t] of Object.entries(f.values as Record<string, unknown>)) if (isTone(t) && k.length <= 80) values[k] = t
    if (Object.keys(values).length) out.values = values
  }
  if (f.changes && typeof f.changes === 'object') {
    const c = f.changes as Record<string, unknown>
    const changes: ChangeFormat = {}
    if (c.effect === 'flash' || c.effect === 'stay' || c.effect === 'off') changes.effect = c.effect
    if (isChangeTone(c.up)) changes.up = c.up
    if (isChangeTone(c.down)) changes.down = c.down
    if (Object.keys(changes).length) out.changes = changes
  }
  return Object.keys(out).length ? out : undefined
}

/** Style rules read from a stored layout (at most 50, each on a column `known` says the table has, or the whole row). */
export function sanitizeRules(v: unknown, known: (id: string) => boolean): StyleRule[] {
  if (!Array.isArray(v)) return []
  const out: StyleRule[] = []
  for (const r of v) {
    if (!r || typeof r !== 'object') continue
    const x = r as Record<string, unknown>
    if (typeof x.id !== 'string' || typeof x.column !== 'string' || (x.column !== WHOLE_ROW && !known(x.column))) continue
    // the condition passes the filter's own shape check: a known operator, operands that are words or numbers
    const when = sanitizeFilter({ join: 'and', items: [x.when] }).items[0]
    if (!when || isGroup(when) || !known(when.field)) continue
    const rule: StyleRule = { id: x.id, column: x.column, when }
    if (isTone(x.text)) rule.text = x.text
    if (isTone(x.ground)) rule.ground = x.ground
    if (x.bold === true) rule.bold = true
    if (rule.text || rule.ground || rule.bold) out.push(rule)
    if (out.length >= 50) break
  }
  return out
}

/** A rule ready to test rows: its predicate over a row's values by column id. */
export type CompiledRule = StyleRule & { test: (get: (field: string) => unknown) => boolean }

/**
 * The rules ready to test rows. A rule whose condition is incomplete or wrong for its column is left out: a filter
 * drops such a condition and keeps every row, a style rule would then style every row.
 */
export function compileRules(rules: readonly StyleRule[], kindOf: (field: string) => FilterKind | undefined, today: string): CompiledRule[] {
  return rules.filter((r) => condProblem(r.when, kindOf(r.when.field)) === null).map((r) => ({ ...r, test: compileFilter({ join: 'and', items: [r.when] }, kindOf, today) }))
}

/** A rule's condition with nothing typed in it yet, as a new rule has: left out when the rules are kept. */
export function blankCond(c: Cond): boolean {
  const a = arity(c.op)
  if (a === 0) return false
  if (a === 'list') return !c.values?.length
  return String(c.value ?? '').trim() === '' && (a !== 2 || String(c.value2 ?? '').trim() === '')
}

/** The span of a column's figures in a table (bars and scales measure against it). */
export type Range = { min: number; max: number; abs: number }

export function rangeOf(values: Iterable<unknown>): Range | null {
  let min = Number.POSITIVE_INFINITY
  let max = Number.NEGATIVE_INFINITY
  let n = 0
  for (const v of values) {
    if (typeof v !== 'number' || !Number.isFinite(v)) continue
    n += 1
    if (v < min) min = v
    if (v > max) max = v
  }
  return n ? { min, max, abs: Math.max(Math.abs(min), Math.abs(max)) } : null
}

const mix = (token: string, pct: number, onto = 'transparent') => `color-mix(in oklab, var(--${token}) ${Math.round(pct)}%, ${onto})`

/** A bar under the figure: its length is the figure against the largest in the table (negatives from the same edge). */
export function barStyle(tone: Tone, v: unknown, range: Range | null): CSSProperties | undefined {
  if (typeof v !== 'number' || !range || range.abs <= 0) return undefined
  const pct = Math.min(100, (Math.abs(v) / range.abs) * 100)
  const colour = mix(TONE_COLOUR[tone], 38)
  return { backgroundImage: `linear-gradient(to right, ${colour} 0, ${colour} ${pct.toFixed(1)}%, transparent ${pct.toFixed(1)}%)` }
}

/** A ground that follows the figure: gain / loss by sign and size, or green → amber → red from the lowest to the highest. */
export function scaleStyle(kind: ScaleKind, v: unknown, range: Range | null): CSSProperties | undefined {
  if (typeof v !== 'number' || !range) return undefined
  if (kind === 'gain-loss') {
    if (v === 0 || range.abs <= 0) return undefined
    const pct = 6 + 26 * Math.min(1, Math.abs(v) / range.abs)
    return { backgroundColor: mix(v > 0 ? 'success' : 'destructive', pct, 'var(--card)') }
  }
  const t = range.max > range.min ? (v - range.min) / (range.max - range.min) : 0.5
  const colour = t < 0.5 ? mix('warning', (t / 0.5) * 100, 'var(--success)') : mix('destructive', ((t - 0.5) / 0.5) * 100, 'var(--warning)')
  return { backgroundColor: `color-mix(in oklab, ${colour} 24%, var(--card))` }
}
