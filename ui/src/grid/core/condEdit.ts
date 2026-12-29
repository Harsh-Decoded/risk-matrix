// One condition of a filter or a style rule as its line edits it: the operators it offers (the kind's own, value lists
// left to the value list) and a condition given another operator, keeping what still makes sense of what was typed.
import { OPS, arity, type Cond, type FilterKind, type Op } from '@/lib/filters'

/** The operators of a condition line: the kind's own, without includes / excludes (the value list does those). */
export const condOps = (kind: FilterKind): Op[] => OPS[kind].filter((o) => arity(o) !== 'list')

/** A condition with its operator changed, keeping operands that still make sense. */
export function withOp(c: Cond, op: Op): Cond {
  const a = arity(op)
  if (a === 0) return { field: c.field, op }
  if (a === 'list') return { field: c.field, op, values: c.values ?? (c.value !== undefined && c.value !== '' ? [c.value] : []) }
  if (a === 2) return { field: c.field, op, value: c.value ?? '', value2: c.value2 ?? '' }
  return { field: c.field, op, value: c.value ?? c.values?.[0] ?? '' }
}
