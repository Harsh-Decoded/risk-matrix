// The filter of a grid: typed operators per column in groups that match all or any of their lines. Pure: no React.

export type FilterKind = 'text' | 'number' | 'date' | 'bool'

export type Op =
  | 'contains'
  | 'equals'
  | 'starts_with'
  | 'in'
  | 'not_in'
  | 'eq'
  | 'ne'
  | 'gt'
  | 'ge'
  | 'lt'
  | 'le'
  | 'between'
  | 'on'
  | 'before'
  | 'after'
  | 'relative'
  | 'is_true'
  | 'is_false'
  | 'blank'
  | 'not_blank'

export type Scalar = string | number

export type Cond = { field: string; op: Op; value?: Scalar; value2?: Scalar; values?: Scalar[] }
export type Group = { join: 'and' | 'or'; items: FilterNode[] }
export type FilterNode = Cond | Group

export const isGroup = (n: FilterNode): n is Group => 'items' in n
export const emptyFilter = (): Group => ({ join: 'and', items: [] })

/** Operators each kind offers, in menu order. */
export const OPS: Record<FilterKind, Op[]> = {
  text: ['contains', 'equals', 'starts_with', 'in', 'not_in', 'blank', 'not_blank'],
  number: ['eq', 'ne', 'gt', 'ge', 'lt', 'le', 'between', 'in', 'not_in', 'blank', 'not_blank'],
  // value lists on dates come from the header filter's value list; they run in the browser only
  date: ['on', 'before', 'after', 'between', 'relative', 'in', 'not_in', 'blank', 'not_blank'],
  bool: ['is_true', 'is_false'],
}

// operators in words
export const OP_LABEL: Record<Op, string> = {
  contains: 'contains',
  equals: 'equals',
  starts_with: 'starts with',
  in: 'includes',
  not_in: 'excludes',
  eq: 'equals',
  ne: 'not equal to',
  gt: 'greater than',
  ge: 'at least',
  lt: 'less than',
  le: 'at most',
  between: 'between',
  on: 'on',
  before: 'before',
  after: 'after',
  relative: 'within days',
  is_true: 'is yes',
  is_false: 'is no',
  blank: 'is blank',
  not_blank: 'is not blank',
}

/** How many operands an operator takes: 0, 1, 2 (between / relative range) or a list. */
export function arity(op: Op): 0 | 1 | 2 | 'list' {
  if (op === 'blank' || op === 'not_blank' || op === 'is_true' || op === 'is_false') return 0
  if (op === 'between') return 2
  if (op === 'in' || op === 'not_in') return 'list'
  return 1
}

export const defaultOp = (k: FilterKind): Op => (k === 'number' ? 'eq' : k === 'date' ? 'on' : k === 'bool' ? 'is_true' : 'contains')

// ───────────────────────── value parsing ─────────────────────────

/** "1,00,000" → 100000; blank / junk → null. */
export function toNum(v: Scalar | undefined | null): number | null {
  if (v === undefined || v === null) return null
  if (typeof v === 'number') return Number.isFinite(v) ? v : null
  const s = v.trim().replace(/,/g, '')
  if (s === '') return null
  const n = Number(s)
  return Number.isFinite(n) ? n : null
}

const DATE_RE = /^\d{4}-\d{2}-\d{2}$/
export const toDate = (v: Scalar | undefined | null): string | null => (typeof v === 'string' && DATE_RE.test(v.trim()) ? v.trim() : null)
const lower = (v: unknown): string | null =>
  v === null || v === undefined ? null : typeof v === 'string' ? v.trim().toLowerCase() : typeof v === 'number' ? String(v) : null

function shiftDays(today: string, days: number): string {
  const d = new Date(`${today}T00:00:00Z`)
  d.setUTCDate(d.getUTCDate() + days)
  return d.toISOString().slice(0, 10)
}

/** Why a condition is incomplete or invalid for its kind (null = fine). */
export function condProblem(c: Cond, kind: FilterKind | undefined): string | null {
  if (!kind) return `unknown field ${c.field}`
  if (!OPS[kind].includes(c.op)) return `${OP_LABEL[c.op]} does not apply here`
  const a = arity(c.op)
  if (a === 0) return null
  if (a === 'list') {
    if (!c.values?.length) return 'pick at least one value'
    if (kind === 'number' && c.values.some((v) => toNum(v) === null)) return 'list values must be numbers'
    return null
  }
  const check = (v: Scalar | undefined) => {
    if (c.op === 'relative') return toNum(v) !== null && Number.isInteger(toNum(v)) ? null : 'whole number of days'
    if (kind === 'number') return toNum(v) === null ? 'enter a number' : null
    if (kind === 'date') return toDate(v) === null ? 'enter a date' : null
    return v === undefined || String(v).trim() === '' ? 'enter a value' : null
  }
  return check(c.value) ?? (a === 2 ? check(c.value2) : null)
}

/** Drops incomplete conditions and empty groups (what the user is still typing never filters). */
export function prune(g: Group, kindOf: (field: string) => FilterKind | undefined): Group {
  const items: FilterNode[] = []
  for (const it of g.items) {
    if (isGroup(it)) {
      const sub = prune(it, kindOf)
      if (sub.items.length) items.push(sub)
    } else if (condProblem(it, kindOf(it.field)) === null) items.push(it)
  }
  return { join: g.join, items }
}

export const conditionCount = (g: Group): number => g.items.reduce((n, it) => n + (isGroup(it) ? conditionCount(it) : 1), 0)

// ───────────────────────── evaluation ─────────────────────────

export type Getter = (field: string) => unknown
export type Predicate = (get: Getter) => boolean

const isBlank = (v: unknown) => v === null || v === undefined || (typeof v === 'string' && v.trim() === '') || (typeof v === 'number' && !Number.isFinite(v))

function compileCond(c: Cond, kind: FilterKind, today: string): Predicate {
  const f = c.field
  switch (c.op) {
    case 'blank':
      return (g) => isBlank(g(f))
    case 'not_blank':
      return (g) => !isBlank(g(f))
    case 'contains': {
      const n = lower(c.value) ?? ''
      return (g) => lower(g(f))?.includes(n) ?? false
    }
    case 'equals': {
      const n = lower(c.value) ?? ''
      return (g) => lower(g(f)) === n
    }
    case 'starts_with': {
      const n = lower(c.value) ?? ''
      return (g) => lower(g(f))?.startsWith(n) ?? false
    }
    case 'in':
    case 'not_in': {
      const neg = c.op === 'not_in'
      if (kind === 'number') {
        const set = new Set((c.values ?? []).map(toNum).filter((x): x is number => x !== null))
        return (g) => {
          const v = toNum(g(f) as Scalar)
          return (v !== null && set.has(v)) !== neg
        }
      }
      const set = new Set((c.values ?? []).map((x) => lower(x) ?? ''))
      return (g) => {
        const v = lower(g(f))
        return (v !== null && set.has(v)) !== neg
      }
    }
    case 'eq':
    case 'ne':
    case 'gt':
    case 'ge':
    case 'lt':
    case 'le': {
      const b = toNum(c.value) ?? 0
      const op = c.op
      return (g) => {
        const a = g(f)
        if (typeof a !== 'number' || !Number.isFinite(a)) return false
        return op === 'eq' ? a === b : op === 'ne' ? a !== b : op === 'gt' ? a > b : op === 'ge' ? a >= b : op === 'lt' ? a < b : a <= b
      }
    }
    case 'between': {
      if (kind === 'date') {
        const [lo, hi] = [toDate(c.value) ?? '', toDate(c.value2) ?? ''].sort()
        return (g) => {
          const a = toDate(g(f) as Scalar)
          return a !== null && a >= (lo as string) && a <= (hi as string)
        }
      }
      const x = toNum(c.value) ?? 0
      const y = toNum(c.value2) ?? 0
      const lo = Math.min(x, y)
      const hi = Math.max(x, y)
      return (g) => {
        const a = g(f)
        return typeof a === 'number' && a >= lo && a <= hi
      }
    }
    case 'on':
    case 'before':
    case 'after': {
      const d = toDate(c.value) ?? ''
      const op = c.op
      return (g) => {
        const a = toDate(g(f) as Scalar)
        if (a === null) return false
        return op === 'on' ? a === d : op === 'before' ? a < d : a > d
      }
    }
    case 'relative': {
      const d1 = Math.trunc(toNum(c.value) ?? 0)
      const d2 = c.value2 === undefined ? 0 : Math.trunc(toNum(c.value2) ?? 0)
      const lo = shiftDays(today, Math.min(d1, d2))
      const hi = shiftDays(today, Math.max(d1, d2))
      return (g) => {
        const a = toDate(g(f) as Scalar)
        return a !== null && a >= lo && a <= hi
      }
    }
    case 'is_true':
      return (g) => g(f) === true
    case 'is_false':
      return (g) => g(f) === false
  }
}

/** Compiles a (pruned) filter once; the predicate reads each row through `get`. An empty filter matches all. */
export function compileFilter(g: Group, kindOf: (field: string) => FilterKind | undefined, today: string): Predicate {
  const parts: Predicate[] = []
  for (const it of g.items) {
    if (isGroup(it)) {
      if (conditionCount(it) > 0) parts.push(compileFilter(it, kindOf, today))
    } else {
      const k = kindOf(it.field)
      if (k && condProblem(it, k) === null) parts.push(compileCond(it, k, today))
    }
  }
  if (parts.length === 0) return () => true
  return g.join === 'or' ? (get) => parts.some((p) => p(get)) : (get) => parts.every((p) => p(get))
}

/** Groups nest at most this deep (root = 1). */
export const FILTER_MAX_DEPTH = 8

// ───────────────────────── words & editing ─────────────────────────

/** Plain-language label: `Segment includes NSEFO, NSECM`, `Margin greater than 1,00,000`, `(Symbol starts with NIFTY or Qty not equal to 0)`. */
export function describe(n: FilterNode, captionOf: (field: string) => string): string {
  if (isGroup(n)) {
    const inner = n.items.map((it) => describe(it, captionOf)).join(n.join === 'or' ? ' or ' : ' and ')
    return n.items.length > 1 ? `(${inner})` : inner
  }
  const fmt = (v: Scalar | undefined) => {
    const x = typeof v === 'number' ? v : toNum(v)
    return typeof v === 'number' || (x !== null && typeof v === 'string' && /^[\d,.\-\s]+$/.test(v)) ? (x as number).toLocaleString('en-IN') : String(v ?? '')
  }
  const cap = captionOf(n.field)
  switch (arity(n.op)) {
    case 0:
      return `${cap} ${OP_LABEL[n.op]}`
    case 'list': {
      const vs = n.values ?? []
      if (vs.length === 0) return `${cap}: nothing ticked, not applied`
      // as stored: a list may hold ids (tokens), which are never digit-grouped
      const shown = vs.slice(0, 3).map(String).join(', ')
      return `${cap} ${n.op === 'in' ? 'includes' : 'excludes'} ${shown}${vs.length > 3 ? ` +${vs.length - 3}` : ''}`
    }
    case 2:
      return `${cap} between ${fmt(n.value)} and ${fmt(n.value2)}`
    default:
      return n.op === 'relative' ? `${cap} within ${n.value} days` : `${cap} ${OP_LABEL[n.op]} ${fmt(n.value)}`
  }
}

export function removeAt(g: Group, index: number): Group {
  return { join: g.join, items: g.items.filter((_, i) => i !== index) }
}

// ───────── header filter ─────────

/** The two parts a column's header filter keeps: a condition (any operator but a list) and a value list. */
export type HeaderPart = 'cond' | 'list'
const partOf = (c: Cond): HeaderPart => (arity(c.op) === 'list' ? 'list' : 'cond')

/** A column's header filter, read from the AND root's top-level conditions on that field. */
export function headerFilter(g: Group, field: string): { cond?: Cond; list?: Cond } {
  if (g.join !== 'and') return {}
  const mine = g.items.filter((it): it is Cond => !isGroup(it) && it.field === field)
  return { cond: mine.find((c) => partOf(c) === 'cond'), list: mine.find((c) => partOf(c) === 'list') }
}

/** Replaces (or adds, or with null removes) one part of a column's header filter. An OR root is kept as one item. */
export function setHeaderPart(g: Group, field: string, part: HeaderPart, c: Cond | null): Group {
  const root: Group = g.join === 'and' ? g : { join: 'and', items: g.items.length ? [g] : [] }
  const i = root.items.findIndex((it) => !isGroup(it) && it.field === field && partOf(it) === part)
  const items = [...root.items]
  if (i >= 0) {
    if (c) items[i] = c
    else items.splice(i, 1)
  } else if (c) items.push(c)
  return { join: 'and', items }
}

/** Drops both parts of a column's header filter. */
export const clearHeader = (g: Group, field: string): Group => setHeaderPart(setHeaderPart(g, field, 'cond', null), field, 'list', null)

/** The values ticked in a column's value list: every value while there is no list, else what the list keeps. */
export function tickedValues(list: Cond | undefined, domain: readonly Scalar[]): Set<string> {
  const all = domain.map(String)
  // no list: nothing ticked, which keeps every row (a list opens empty, the user ticks what to keep)
  if (!list) return new Set()
  const named = new Set((list.values ?? []).map(String))
  return new Set(list.op === 'not_in' ? all.filter((v) => !named.has(v)) : all.filter((v) => named.has(v)))
}

/**
 * The value list for a set of ticked values: none when every value is ticked; otherwise the shorter of "in" the
 * ticked ones (includes) or the unticked ones (excludes; a value that arrives later stays shown).
 */
export function listCond(field: string, domain: readonly Scalar[], ticked: ReadonlySet<string>): Cond | null {
  const on = domain.filter((v) => ticked.has(String(v)))
  const off = domain.filter((v) => !ticked.has(String(v)))
  if (off.length === 0 || on.length === 0) return null
  return on.length <= off.length ? { field, op: 'in', values: on } : { field, op: 'not_in', values: off }
}

/** Shape check of a filter read from the server or storage (drops anything malformed). */
export function sanitizeFilter(v: unknown, depth = 1): Group {
  if (!v || typeof v !== 'object' || depth > FILTER_MAX_DEPTH) return emptyFilter()
  const g = v as { join?: unknown; items?: unknown }
  const items: FilterNode[] = []
  for (const it of Array.isArray(g.items) ? g.items : []) {
    if (it && typeof it === 'object' && 'items' in it) items.push(sanitizeFilter(it, depth + 1))
    else if (it && typeof it === 'object' && typeof (it as Cond).field === 'string' && typeof (it as Cond).op === 'string' && (it as Cond).op in OP_LABEL) {
      const c = it as Cond
      const sc = (x: unknown): Scalar | undefined => (typeof x === 'string' || typeof x === 'number' ? x : undefined)
      items.push({
        field: c.field,
        op: c.op,
        ...(sc(c.value) !== undefined ? { value: sc(c.value) } : {}),
        ...(sc(c.value2) !== undefined ? { value2: sc(c.value2) } : {}),
        ...(Array.isArray(c.values) ? { values: c.values.map(sc).filter((x): x is Scalar => x !== undefined) } : {}),
      })
    }
  }
  return { join: g.join === 'or' ? 'or' : 'and', items }
}
