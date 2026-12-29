// The operand boxes of a condition line: one, two for between, none for an operator that needs none. Value lists are not
// here: a column's value list does includes / excludes.
import { Input } from '@/components/ui/input'
import { Note } from '@/components/app/text'
import { OP_LABEL, arity, type Cond, type FilterKind } from '@/lib/filters'
import { COND_BOX, COND_NO_OPERAND, COND_OPERANDS } from './look'

export function Operands({ cond, kind, onChange, label }: { cond: Cond; kind: FilterKind; onChange: (c: Cond) => void; label: string }) {
  const a = arity(cond.op)
  const type = kind === 'date' && cond.op !== 'relative' ? 'date' : 'text'
  const mode = kind === 'number' || cond.op === 'relative' ? 'decimal' : undefined
  if (a === 0 || a === 'list') return <Note className={COND_NO_OPERAND}>{OP_LABEL[cond.op]}</Note>
  const placeholder = cond.op === 'relative' ? 'days' : kind === 'number' ? 'number' : kind === 'date' ? 'date' : 'text'
  return (
    <span className={COND_OPERANDS}>
      <Input
        className={COND_BOX}
        type={type}
        inputMode={mode}
        placeholder={placeholder}
        aria-label={label}
        value={cond.value === undefined ? '' : String(cond.value)}
        onChange={(e) => onChange({ ...cond, value: e.target.value })}
      />
      {a === 2 && (
        <Input
          className={COND_BOX}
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
