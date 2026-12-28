// Which table a sheet works on, when the grid has one per level (each keeps its own columns and filter).
import { Field, FieldTitle } from '@/components/ui/field'
import { SelectField } from '@/components/app/form'

export function TablePick({ tables, value, onChange }: { tables: readonly { index: number; label: string }[]; value: number; onChange: (table: number) => void }) {
  if (tables.length < 2) return null
  return (
    <Field orientation="horizontal" className="justify-between">
      <FieldTitle>Table</FieldTitle>
      <SelectField value={String(value)} options={tables.map((t) => ({ value: String(t.index), label: t.label }))} onValueChange={(v) => onChange(Number(v))} aria-label="Table" />
    </Field>
  )
}
