// A column's distinct values for its header filter: every value the rows hold, each with the number of rows that hold
// it, in the column's own order. Nothing is capped: the list draws only the lines in view, so a column of 30,000
// symbols lists all of them and a search looks through all of them.
import type { FilterKind } from '@/lib/filters'

/** The value list's entry for the empty cells (stored in a filter as '') */
export const BLANK_LABEL = '(blank)'

export type ValueEntry = {
  /** the value as the filter compares it (null = blank) */
  value: string | number | null
  /** the value as the column shows it ("(blank)" for a blank) */
  label: string
  /** rows holding it */
  count: number
}

const collator = new Intl.Collator('en', { numeric: true, sensitivity: 'base' })

const blankValue = (v: unknown) => v === null || v === undefined || (typeof v === 'string' && v.trim() === '') || (typeof v === 'number' && !Number.isFinite(v))

/**
 * Distinct values with their counts; numbers in numeric order, words in natural order, the blank first. Words compare
 * as stored, not as labelled: a date's label (26-Dec-2026) starts with its day, its stored form with its year.
 */
export function valueIndex(values: Iterable<unknown>, label: (v: string | number) => string): ValueEntry[] {
  const counts = new Map<string | number, number>()
  let blanks = 0
  for (const v of values) {
    if (blankValue(v)) {
      blanks += 1
      continue
    }
    const k = typeof v === 'number' ? v : String(v)
    counts.set(k, (counts.get(k) ?? 0) + 1)
  }
  const out: ValueEntry[] = []
  for (const [value, count] of counts) out.push({ value, label: label(value), count })
  out.sort((a, b) =>
    typeof a.value === 'number' && typeof b.value === 'number' ? a.value - b.value : collator.compare(String(a.value), String(b.value)),
  )
  if (blanks) out.unshift({ value: null, label: BLANK_LABEL, count: blanks })
  return out
}

/**
 * The entries a search keeps: every word of the search must appear in the label (or the plain value), case and accents
 * ignored, in any order ("nifty ce 24" finds "NIFTY 26DEC2026 24000 CE").
 */
export function searchValues(entries: readonly ValueEntry[], search: string): ValueEntry[] {
  const words = fold(search).split(/\s+/).filter(Boolean)
  if (!words.length) return [...entries]
  return entries.filter((e) => {
    const hay = `${fold(e.label)} ${e.value === null ? '' : fold(String(e.value))}`
    return words.every((w) => hay.includes(w))
  })
}

const fold = (s: string) => s.normalize('NFKD').replace(/[̀-ͯ]/g, '').toLowerCase()

/** The key a value list uses for a value (blank as the empty string, the way the filter stores it). */
export const entryKey = (v: string | number | null) => (v === null ? '' : String(v))

/**
 * A cell's value as the grid's filters read it: an empty text or date cell reads as the empty string, which is how a
 * value list stores its "(blank)" entry, so ticking (blank) keeps the empty cells and unticking it drops them. Every
 * other condition reads the empty string and nothing alike.
 */
export const filterValue = (v: unknown, kind: FilterKind): unknown => ((v === null || v === undefined) && kind !== 'number' ? '' : v)
