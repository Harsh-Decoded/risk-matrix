// Values of any form in words, never as JSON: the two sides of a change in the audit log, field by field.
import type { JsonValue } from './server/types'

type JsonObject = { [k: string]: JsonValue }

const isObject = (v: JsonValue | undefined): v is JsonObject => !!v && typeof v === 'object' && !Array.isArray(v)

/** A stored name in words: `last_trade_at` becomes "Last trade at". */
export function words(key: string): string {
  const s = key.replace(/[_.]+/g, ' ').trim()
  return s ? s.charAt(0).toUpperCase() + s.slice(1) : key
}

const scalarText = (v: JsonValue): string => {
  if (v === null || v === '') return 'Not set'
  if (typeof v === 'boolean') return v ? 'Yes' : 'No'
  return String(v)
}

type Leaf = { path: string; label: string; text: string }

/** A value as single fields with their names: a record by its fields, a list of records by number, a plain list on one line. */
function leaves(v: JsonValue): Leaf[] {
  const out: Leaf[] = []
  const walk = (x: JsonValue, path: string[], labels: string[]) => {
    const add = (text: string) => out.push({ path: path.join('.'), label: labels.join(' / ') || 'Value', text })
    if (Array.isArray(x)) {
      if (x.some(isObject)) x.forEach((item, i) => walk(item, [...path, String(i)], [...labels, String(i + 1)]))
      else add(x.length ? x.map(scalarText).join(', ') : 'None')
    } else if (isObject(x)) {
      const entries = Object.entries(x)
      if (!entries.length && path.length) add('None')
      for (const [k, y] of entries) walk(y, [...path, k], [...labels, words(k)])
    } else add(scalarText(x))
  }
  if (v !== null) walk(v, [], [])
  return out
}

export type FieldChange = { path: string; field: string; before: string | null; after: string | null; changed: boolean }

/** Field by field, before and after (null = not there), in the order the fields first appear. */
export function diffFields(before: JsonValue, after: JsonValue): FieldChange[] {
  const b = new Map(leaves(before).map((l) => [l.path, l]))
  const a = new Map(leaves(after).map((l) => [l.path, l]))
  const paths = [...new Set([...b.keys(), ...a.keys()])]
  return paths.map((path) => {
    const bv = b.get(path)
    const av = a.get(path)
    return { path, field: (av ?? bv)!.label, before: bv?.text ?? null, after: av?.text ?? null, changed: bv?.text !== av?.text }
  })
}
