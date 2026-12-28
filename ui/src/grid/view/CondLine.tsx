// A column's condition line in its header filter: [operator] [operand], the operator a stock select (a box with its
// arrow, so it reads as something to pick) with the operators in words. An empty operand removes the condition.
import { useState } from 'react'
import { SelectField } from '@/components/app/form'
import { OP_LABEL, arity, defaultOp, type Cond, type FilterKind, type Op } from '@/lib/filters'
import { condOps, withOp } from '../core/condEdit'
import { COND_LINE, COND_OP } from './look'
import { Operands } from './Operands'

export function CondLine({
  field,
  kind,
  caption,
  cond,
  onChange,
}: {
  field: string
  kind: FilterKind
  caption: string
  cond: Cond | undefined
  onChange: (c: Cond | null) => void
}) {
  // the operator picked while the operand is still empty (an empty condition is not part of the filter)
  const [draftOp, setDraftOp] = useState<Op>(() => defaultOp(kind))
  const c = cond ?? withOp({ field, op: draftOp }, draftOp)
  const commit = (next: Cond) => {
    const a = arity(next.op)
    const empty = a === 0 ? false : String(next.value ?? '').trim() === '' && (a !== 2 || String(next.value2 ?? '').trim() === '')
    if (empty) setDraftOp(next.op)
    onChange(empty ? null : next)
  }
  return (
    <div className={COND_LINE}>
      <SelectField
        value={c.op}
        options={condOps(kind).map((o) => ({ value: o, label: OP_LABEL[o] }))}
        onValueChange={(op) => commit(withOp(c, op as Op))}
        aria-label={`${caption}: how to compare`}
        className={COND_OP}
      />
      <Operands cond={c} kind={kind} onChange={commit} label={`${caption} condition`} />
    </div>
  )
}
