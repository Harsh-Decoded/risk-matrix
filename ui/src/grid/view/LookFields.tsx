// How the whole grid looks, beyond a column's own format: every other row shaded (a grid of rows only), the unit money
// shows in, which row marks show. In the toolbar's Look window and among the phone's tools.
import { Checkbox } from '@/components/ui/checkbox'
import { Field, FieldGroup, FieldLabel, FieldLegend, FieldSet, FieldTitle } from '@/components/ui/field'
import { SelectField } from '@/components/app/form'
import type { Unit } from '../core/numberFormat'
import type { LookSettings } from '../useLook'

const MONEY_OPTIONS: { value: Unit; label: string }[] = [
  { value: 'rupees', label: 'Rupees' },
  { value: 'thousands', label: 'Thousands' },
  { value: 'lakhs', label: 'Lakhs' },
  { value: 'crores', label: 'Crores' },
  { value: 'short', label: 'Short (Cr, L, K)' },
]

export type LookFieldsProps = {
  look: LookSettings
  onLook: (s: LookSettings) => void
  /** the kinds of row marks (a client in shortfall …) with their on / off switch */
  marks: readonly { id: string; label: string; on: boolean }[]
  onMark: (id: string, on: boolean) => void
  /** the unit of every money column (unless a column has its own) */
  money: Unit
  onMoney: (u: Unit) => void
}

/** The look in words, for the line that leads to it: "Money in lakhs, every other row shaded". */
export function lookWords(p: Pick<LookFieldsProps, 'look' | 'money'>): string {
  const money = MONEY_OPTIONS.find((o) => o.value === p.money)?.label ?? p.money
  return `Money in ${money.toLowerCase()}${p.look.stripes ? ', every other row shaded' : ''}`
}

export function LookFields(p: LookFieldsProps) {
  const { look, onLook } = p
  return (
    <>
      <Field orientation="horizontal">
        <Checkbox id="grid-look-stripes" checked={look.stripes} onCheckedChange={(on) => onLook({ stripes: !!on })} />
        <FieldLabel htmlFor="grid-look-stripes">Shade every other row</FieldLabel>
      </Field>
      <Field orientation="horizontal" className="justify-between">
        <FieldTitle id="grid-look-money">Show money in</FieldTitle>
        <SelectField value={p.money} options={MONEY_OPTIONS} onValueChange={(v) => p.onMoney(v as Unit)} aria-label="Show money in" size="sm" />
      </Field>
      {p.marks.length > 0 && (
        <FieldSet>
          <FieldLegend variant="label">Mark rows</FieldLegend>
          <FieldGroup data-slot="checkbox-group">
            {p.marks.map((m) => (
              <Field key={m.id} orientation="horizontal">
                <Checkbox id={`grid-mark-${m.id}`} checked={m.on} onCheckedChange={(on) => p.onMark(m.id, !!on)} />
                <FieldLabel htmlFor={`grid-mark-${m.id}`}>{m.label}</FieldLabel>
              </Field>
            ))}
          </FieldGroup>
        </FieldSet>
      )}
    </>
  )
}
