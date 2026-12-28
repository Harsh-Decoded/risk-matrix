// Editing one filter condition: operator menu + operand input(s) or value list. Used by the header filter's condition
// line (number and date columns) and by the filter builder (a full row with a field picker).
import { useState } from 'react'
import { ChevronDownIcon, ListFilterIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { DropdownMenu, DropdownMenuContent, DropdownMenuGroup, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { Input } from '@/components/ui/input'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { OPS, OP_LABEL, arity, defaultOp, type Cond, type FilterKind, type Op, type Scalar } from '@/lib/filters'
import { ValuePicker } from './ValuePicker'


/** A condition with its operator changed, keeping operands that still make sense. */
export function withOp(c: Cond, op: Op): Cond {
  const a = arity(op)
  if (a === 0) return { field: c.field, op }
  if (a === 'list') return { field: c.field, op, values: c.values ?? (c.value !== undefined && c.value !== '' ? [c.value] : []) }
  if (a === 2) return { field: c.field, op, value: c.value ?? '', value2: c.value2 ?? '' }
  return { field: c.field, op, value: c.value ?? c.values?.[0] ?? '' }
}

/**
 * The operator menu; `ops` narrows the kind's operators (the header filter's condition line has no lists). Drawn as a box
 * with its arrow, so it reads as something to pick rather than as text.
 */
export function OpMenu({ kind, op, onChange, ops = OPS[kind] }: { kind: FilterKind; op: Op; onChange: (op: Op) => void; ops?: readonly Op[] }) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger render={<Button variant="outline" size="sm" className="min-w-28 shrink-0 justify-between" aria-label={`Operator: ${OP_LABEL[op]}`} title={OP_LABEL[op]} />}>
          {OP_LABEL[op]}
          <ChevronDownIcon data-icon="inline-end" />
        </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="w-40">
        <DropdownMenuGroup>
          <DropdownMenuRadioGroup value={op} onValueChange={(v) => onChange(v as Op)}>
            {ops.map((o) => (
              <DropdownMenuRadioItem key={o} value={o} closeOnClick>
                {OP_LABEL[o]}
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        </DropdownMenuGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

/** Operand input(s) for a condition; `domain` feeds the value list of includes / excludes. */
export function Operands({
  cond,
  kind,
  onChange,
  domain,
  label,
}: {
  cond: Cond
  kind: FilterKind
  onChange: (c: Cond) => void
  domain: () => Scalar[]
  label: string
}) {
  const a = arity(cond.op)
  const type = kind === 'date' && cond.op !== 'relative' ? 'date' : 'text'
  const mode = kind === 'number' || cond.op === 'relative' ? 'decimal' : undefined
  if (a === 0) return <span className="flex-1 truncate text-xs text-muted-foreground">{OP_LABEL[cond.op]}</span>
  if (a === 'list') {
    const n = cond.values?.length ?? 0
    return (
      <Popover>
        <PopoverTrigger render={<Button variant="outline" size="sm" className="min-w-0 flex-1 justify-start" aria-label={`${label}: pick values`} />}>
            <ListFilterIcon data-icon="inline-start" />
            <span className="truncate">{n === 0 ? 'Pick values' : n <= 2 ? cond.values!.join(', ') : `${n} values`}</span>
          </PopoverTrigger>
        <PopoverContent align="start" className="w-auto p-0">
          <ValuePicker domain={domain()} values={cond.values ?? []} onChange={(values) => onChange({ ...cond, values })} />
        </PopoverContent>
      </Popover>
    )
  }
  const placeholder = cond.op === 'relative' ? 'days' : kind === 'number' ? 'number' : kind === 'date' ? 'date' : 'text'
  return (
    <span className="flex min-w-0 flex-1 items-center gap-0.5">
      <Input
        className="min-w-0 flex-1"
        type={type}
        inputMode={mode}
        placeholder={placeholder}
        aria-label={label}
        value={cond.value === undefined ? '' : String(cond.value)}
        onChange={(e) => onChange({ ...cond, value: e.target.value })}
      />
      {a === 2 && (
        <Input
          className="min-w-0 flex-1"
          type={type}
          inputMode={mode}
          placeholder="and"
          aria-label={`${label} (upper bound)`}
          value={cond.value2 === undefined ? '' : String(cond.value2)}
          onChange={(e) => onChange({ ...cond, value2: e.target.value })}
        />
      )}
    </span>
  )
}

/** Operators of the header filter's condition line: the kind's own, lists left to the value list under it. */
export const condOps = (kind: FilterKind): Op[] => OPS[kind].filter((o) => arity(o) !== 'list')

/** The header filter's condition line of one column: [operator] [operand]; an empty operand removes the condition. */
export function CondLine({
  field,
  kind,
  caption,
  cond,
  onChange,
  domain,
}: {
  field: string
  kind: FilterKind
  caption: string
  cond: Cond | undefined
  onChange: (c: Cond | null) => void
  domain: () => Scalar[]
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
    <div className="flex items-center gap-1">
      <OpMenu kind={kind} op={c.op} ops={condOps(kind)} onChange={(op) => commit(withOp(c, op))} />
      <Operands cond={c} kind={kind} onChange={commit} domain={domain} label={`${caption} condition`} />
    </div>
  )
}
