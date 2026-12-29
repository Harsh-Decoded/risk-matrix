// How a figure reads in a cell: decimals, digit grouping, the unit it is shown in, negatives, zero and the plus sign.
// A format is compiled once into a function over a cached Intl.NumberFormat: building a formatter per call (what
// `toLocaleString` with options does) costs about fifty times more, and a scrolled grid formats every visible figure.

/** Digit grouping: Indian 12,34,567 / international 1,234,567 / none 1234567. */
export type Grouping = 'indian' | 'international' | 'none'
/**
 * The unit a figure is shown in. `short` picks the largest of Cr / L / K the figure reaches (12.35 Cr, 4.56 L,
 * 78.90 K), the way trading screens abbreviate rupees.
 */
export type Unit = 'rupees' | 'thousands' | 'lakhs' | 'crores' | 'short'
/** A negative figure: a leading minus or in brackets. */
export type Negative = 'minus' | 'brackets'
/** What a figure that rounds to zero shows. */
export type ZeroAs = 'zero' | 'dash' | 'blank'

export type NumberFormat = {
  decimals: number
  grouping: Grouping
  unit: Unit
  negative: Negative
  zero: ZeroAs
  /** a gain carries its plus sign (+1,250.00) */
  plus: boolean
}

export const DEFAULT_NUMBER_FORMAT: NumberFormat = { decimals: 2, grouping: 'indian', unit: 'rupees', negative: 'minus', zero: 'zero', plus: false }

export const MAX_DECIMALS = 8

const DIVISOR: Record<Exclude<Unit, 'short'>, number> = { rupees: 1, thousands: 1_000, lakhs: 100_000, crores: 10_000_000 }
const SHORT_STEPS: readonly { at: number; suffix: string }[] = [
  { at: 10_000_000, suffix: ' Cr' },
  { at: 100_000, suffix: ' L' },
  { at: 1_000, suffix: ' K' },
]

/**
 * The step of the short unit a figure reads in: the largest it reaches, counting the rounding to the shown decimals, so
 * a figure just under a step reads as one of it (99,999.6 reads 1.00 L, not 100.00 K). None: plain rupees.
 */
function shortStep(a: number, decimals: number): { at: number; suffix: string } | undefined {
  const i = SHORT_STEPS.findIndex((s) => a >= s.at)
  const step = i < 0 ? undefined : SHORT_STEPS[i]
  const next = i < 0 ? SHORT_STEPS[SHORT_STEPS.length - 1] : SHORT_STEPS[i - 1]
  const size = step?.at ?? 1
  const p = 10 ** decimals
  return next && (Math.round((a / size) * p) / p) * size >= next.at ? next : step
}

const formatters = new Map<string, Intl.NumberFormat>()

/** One Intl formatter per grouping and decimals, made once for the page's life. */
function formatterOf(grouping: Grouping, decimals: number): Intl.NumberFormat {
  const key = `${grouping}|${decimals}`
  let f = formatters.get(key)
  if (!f) {
    f = new Intl.NumberFormat(grouping === 'international' ? 'en-US' : 'en-IN', {
      minimumFractionDigits: decimals,
      maximumFractionDigits: decimals,
      useGrouping: grouping !== 'none',
    })
    formatters.set(key, f)
  }
  return f
}

/**
 * A figure as far as its text shows it, in rupees: rounded to the format's decimals in its unit. Two figures that read
 * the same are equal, so a change too small to see is none.
 */
export function shownFigure(v: number, { decimals, unit }: Pick<NumberFormat, 'decimals' | 'unit'>): number {
  const a = Math.abs(v)
  const size = unit === 'short' ? (shortStep(a, decimals)?.at ?? 1) : DIVISOR[unit]
  const p = 10 ** decimals
  return Math.sign(v) * (Math.round((a / size) * p) / p) * size
}

export const clampDecimals = (d: number) => (Number.isFinite(d) ? Math.min(MAX_DECIMALS, Math.max(0, Math.trunc(d))) : 2)

/**
 * How a column's filter writes its figures (the lowest and highest, the boxes' hints): in rupees whatever unit the column
 * shows, since filters compare unscaled figures, with the column's decimals and grouping, and so they can be typed back
 * (a minus, no plus, zero as a figure).
 */
export const filterFormat = (f: NumberFormat): NumberFormat => ({ ...f, unit: 'rupees', negative: 'minus', plus: false, zero: 'zero' })

/** The text of a blank cell (no value). */
export const BLANK = '—'

/**
 * Compiles a number format into a function from a figure to its text. Non-finite figures (and null) read as a blank;
 * a figure that rounds to zero at the shown decimals reads as the format's zero (never "−0.00").
 */
export function compileNumberFormat(spec: NumberFormat): (v: number | null | undefined) => string {
  const decimals = clampDecimals(spec.decimals)
  const plain = formatterOf(spec.grouping, decimals)
  const zeroText = spec.zero === 'dash' ? BLANK : spec.zero === 'blank' ? '' : plain.format(0)
  const half = 0.5 * 10 ** -decimals
  const signed = (abs: string, negative: boolean, positive: boolean) =>
    negative ? (spec.negative === 'brackets' ? `(${abs})` : `-${abs}`) : positive && spec.plus ? `+${abs}` : abs
  if (spec.unit === 'short') {
    return (v) => {
      if (v === null || v === undefined || !Number.isFinite(v)) return BLANK
      const a = Math.abs(v)
      const step = shortStep(a, decimals)
      const scaled = step ? a / step.at : a
      if (scaled < half) return zeroText
      return signed(`${plain.format(scaled)}${step?.suffix ?? ''}`, v < 0, v > 0)
    }
  }
  const divisor = DIVISOR[spec.unit]
  return (v) => {
    if (v === null || v === undefined || !Number.isFinite(v)) return BLANK
    const a = Math.abs(v) / divisor
    if (a < half) return zeroText
    return signed(plain.format(a), v < 0, v > 0)
  }
}

const compiled = new Map<string, (v: number | null | undefined) => string>()

/** The compiled form of a format, shared by every cell that uses the same one. */
export function numberFormatter(spec: NumberFormat): (v: number | null | undefined) => string {
  const key = `${spec.decimals}|${spec.grouping}|${spec.unit}|${spec.negative}|${spec.zero}|${spec.plus ? 1 : 0}`
  let f = compiled.get(key)
  if (!f) {
    f = compileNumberFormat(spec)
    compiled.set(key, f)
  }
  return f
}
