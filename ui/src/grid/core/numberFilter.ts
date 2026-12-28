// A figure column's header filter as the parts its funnel shows: a quick pick (gains, losses, zero, not zero), a range
// (from, to; either end may stay open) and up to two more conditions joined by and / or. Stored in the table's filter as
// conditions on the column (one condition bare, several as one group), so chips, saved views and view files read it
// like any other filter, and the filter language needs nothing new. The filter editor can write more than the parts
// show (a third condition, a second "any of", groups inside groups): such an item stays in the filter as it is and keeps
// filtering, and a change in the funnel replaces only the items its parts were read from.
import { conditionCount, isGroup, type Cond, type FilterNode, type Group, type Op } from '@/lib/filters'

export type Pick = 'gains' | 'losses' | 'zero' | 'nonzero'
export const PICKS: readonly Pick[] = ['gains', 'losses', 'zero', 'nonzero']
const PICK_OP: Record<Pick, Op> = { gains: 'gt', losses: 'lt', zero: 'eq', nonzero: 'ne' }
const OP_PICK: Partial<Record<Op, Pick>> = { gt: 'gains', lt: 'losses', eq: 'zero', ne: 'nonzero' }

export type NumberParts = {
  pick?: Pick
  from?: number
  to?: number
  /** more conditions, joined by `join` (at most two) */
  extras: Cond[]
  join: 'and' | 'or'
  /** read from a filter: written back, the parts replace only the items they were read from (else every item of the column) */
  read?: true
  /** how many of the column's own conditions the parts cannot show; they keep filtering, Clear filter removes them */
  unshown?: number
}

export const NO_PARTS: NumberParts = { extras: [], join: 'and' }

const isList = (c: Cond) => c.op === 'in' || c.op === 'not_in'
/** A top-level item that is the column's own: a condition on it (not a value list), or a group of only such. */
const own = (it: FilterNode, field: string): boolean => (isGroup(it) ? it.items.length > 0 && it.items.every((x) => own(x, field)) : it.field === field && !isList(it))
const num = (v: unknown): number | undefined => {
  const n = typeof v === 'number' ? v : typeof v === 'string' && v.trim() !== '' ? Number(v) : Number.NaN
  return Number.isFinite(n) ? n : undefined
}
/** A filter's top-level items: an OR root is one item, joined to the column's parts by and. */
const itemsOf = (g: Group): readonly FilterNode[] => (g.join === 'and' ? g.items : g.items.length ? [g] : [])

/** The parts with a condition added, or null when they cannot show it as it is. */
function withCond(p: NumberParts, c: Cond): NumberParts | null {
  const v = num(c.value)
  const pick = v === 0 ? OP_PICK[c.op] : undefined
  if (pick && !p.pick) return { ...p, pick }
  if (c.op === 'between' && p.from === undefined && p.to === undefined && v !== undefined && num(c.value2) !== undefined) return { ...p, from: v, to: num(c.value2) }
  // an end of the range only while it stays a range: "at least 10" and "at most 5" keep nothing, never "5 to 10"
  if (c.op === 'ge' && p.from === undefined && v !== undefined && (p.to === undefined || v <= p.to)) return { ...p, from: v }
  if (c.op === 'le' && p.to === undefined && v !== undefined && (p.from === undefined || v >= p.from)) return { ...p, to: v }
  // the extras join the rest by and: a third one, or one beside a pair of "any of", has no place
  return p.extras.length < 2 && p.join === 'and' ? { ...p, extras: [...p.extras, c] } : null
}

/** The parts with a whole item added (all of it, or nothing), or null when they cannot show it as it is. */
function withItem(p: NumberParts, it: FilterNode): NumberParts | null {
  if (!isGroup(it)) return withCond(p, it)
  if (it.join === 'and') {
    // "all of" joins the rest by and, as the parts do: each of its items finds its own place
    let out: NumberParts | null = p
    for (const x of it.items) out = out && withItem(out, x)
    return out
  }
  if (it.items.length === 1) return withItem(p, it.items[0]!)
  // "any of" two conditions: the extras, while they hold nothing else
  const conds = it.items.filter((x): x is Cond => !isGroup(x))
  return conds.length === 2 && it.items.length === 2 && !p.extras.length ? { ...p, extras: conds, join: 'or' } : null
}

/** The column's parts from the table filter's top level, the items they were read from, and its conditions left over. */
function read(g: Group, field: string): { parts: NumberParts; taken: ReadonlySet<FilterNode> } {
  let parts: NumberParts = { extras: [], join: 'and', read: true }
  const taken = new Set<FilterNode>()
  let unshown = 0
  for (const it of itemsOf(g)) {
    if (!own(it, field)) continue
    const next = withItem(parts, it)
    if (next) {
      parts = next
      taken.add(it)
    } else unshown += isGroup(it) ? conditionCount(it) : 1
  }
  return { parts: unshown ? { ...parts, unshown } : parts, taken }
}

/** The column's parts, read from the table filter's top level. */
export const numberParts = (g: Group, field: string): NumberParts => read(g, field).parts

/**
 * The table filter with the column's parts written in, where the first item they replace stood (so the funnel reads
 * them first again). Parts read from the filter replace the items they were read from; parts made from nothing
 * (NO_PARTS: Clear filter) replace every item of the column's own. Nothing set: those items are removed.
 */
export function setNumberParts(g: Group, field: string, p: NumberParts): Group {
  const root: Group = g.join === 'and' ? g : { join: 'and', items: g.items.length ? [g] : [] }
  const taken = p.read ? read(g, field).taken : null
  const replaced = (it: FilterNode) => (taken ? taken.has(it) : own(it, field))
  const parts: FilterNode[] = []
  if (p.pick) parts.push({ field, op: PICK_OP[p.pick], value: 0 })
  if (p.from !== undefined && p.to !== undefined) parts.push({ field, op: 'between', value: Math.min(p.from, p.to), value2: Math.max(p.from, p.to) })
  else if (p.from !== undefined) parts.push({ field, op: 'ge', value: p.from })
  else if (p.to !== undefined) parts.push({ field, op: 'le', value: p.to })
  const extras = p.extras.slice(0, 2)
  if (extras.length === 1) parts.push(extras[0]!)
  else if (extras.length > 1) parts.push({ join: p.join, items: extras })
  const written: FilterNode[] = parts.length === 1 ? parts : parts.length > 1 ? [{ join: 'and', items: parts }] : []
  const at = root.items.findIndex(replaced)
  const items = at < 0 ? [...root.items, ...written] : [...root.items.slice(0, at), ...written, ...root.items.slice(at + 1).filter((it) => !replaced(it))]
  return { join: 'and', items }
}

/** Whether the column filters anything: its parts, or conditions of its own the parts cannot show. */
export const hasParts = (p: NumberParts) => !!p.pick || p.from !== undefined || p.to !== undefined || p.extras.length > 0 || !!p.unshown
