// The formula columns of a layout: a caption, an expression over the other columns, and what a group line shows. How the
// figures read (decimals, colour, live changes) is the column's own format, set like any other column's. The list on
// top, the form for a new or a picked one under it; an expression is checked as it is typed.
import { useState } from 'react'
import { PencilIcon, Trash2Icon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldDescription, FieldError, FieldGroup, FieldLabel, FieldLegend, FieldSet } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { Item, ItemActions, ItemContent, ItemDescription, ItemGroup, ItemTitle } from '@/components/ui/item'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { SelectField } from '@/components/app/form'
import { EmptyState } from '@/components/app/states'
import type { FormulaRollup } from '@/grid/core/formulas'
import { newFormulaId } from '../core/formulas'
import { checkFormula, type Formula, type FormulaField } from '../core/formulas'
import { EXPRESSION, FORMULA_MARK } from './look'

const FORM = 'grid-formula-form'
const ROLLUPS: { value: FormulaRollup; label: string; hint: string }[] = [
  { value: 'sum', label: 'Sum of the rows', hint: 'The rows’ results added up.' },
  { value: 'totals', label: 'From the totals', hint: 'The formula on the group’s own totals: right for a ratio.' },
  { value: 'none', label: 'Blank', hint: 'Nothing on groups and totals.' },
]
const NEW: Formula = { id: '', caption: '', expr: '' }

export function FormulasDialog({
  formulas,
  fields,
  onChange,
  onClose,
  finalFocus,
}: {
  formulas: readonly Formula[]
  /** the page's own columns, which a formula may name */
  fields: readonly FormulaField[]
  onChange: (formulas: Formula[]) => void
  onClose: () => void
  finalFocus?: () => HTMLElement | boolean
}) {
  // the formula in the form (id '' = a new one)
  const [f, setF] = useState<Formula>(NEW)
  const at = formulas.findIndex((x) => x.id === f.id)
  // a formula may use the formulas above it
  const before = at < 0 ? formulas : formulas.slice(0, at)
  const check = f.expr.trim() ? checkFormula(f.expr, [...fields, ...before.map((x) => ({ id: x.id, header: x.caption }))]) : null
  const bad = check && !check.ok ? check : null
  const rollup = ROLLUPS.find((r) => r.value === (f.rollup ?? 'sum')) ?? ROLLUPS[0]!
  const set = (part: Partial<Formula>) => setF((x) => ({ ...x, ...part }))
  const save = () => {
    if (!check?.ok || !f.caption.trim()) return
    const id = f.id || newFormulaId(new Set([...fields, ...formulas].map((x) => x.id)))
    const next: Formula = { id, caption: f.caption.trim(), expr: f.expr.trim(), ...(f.rollup && f.rollup !== 'sum' ? { rollup: f.rollup } : {}) }
    onChange(at < 0 ? [...formulas, next] : formulas.map((x) => (x.id === id ? next : x)))
    setF(NEW)
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogFrame className="sm:max-w-2xl" finalFocus={finalFocus}>
        <DialogHeader>
          <DialogTitle>Formula columns</DialogTitle>
          <DialogDescription>Columns worked out from the others. Decimals, colours and live changes are set in each column&apos;s Format.</DialogDescription>
        </DialogHeader>
        <DialogBody>
          {formulas.length === 0 ? (
            <EmptyState title="No formula columns yet" hint="Write one below, for example MTM on margin: [MTM] * 100 / [Margin]" />
          ) : (
            <ItemGroup className="gap-1">
              {formulas.map((x) => (
                <Item key={x.id} variant={x.id === f.id ? 'muted' : 'outline'} size="xs">
                  <ItemContent>
                    <ItemTitle>
                      <span className={FORMULA_MARK}>fx</span>
                      {x.caption}
                    </ItemTitle>
                    <ItemDescription className={EXPRESSION}>{x.expr}</ItemDescription>
                  </ItemContent>
                  <ItemActions>
                    <Button variant="ghost" size="xs" onClick={() => setF(x)} aria-label={`Edit ${x.caption}`}>
                      <PencilIcon data-icon="inline-start" />
                      Edit
                    </Button>
                    <Button
                      variant="ghost"
                      size="xs"
                      onClick={() => {
                        onChange(formulas.filter((y) => y.id !== x.id))
                        if (x.id === f.id) setF(NEW)
                      }}
                      aria-label={`Delete ${x.caption}`}
                    >
                      <Trash2Icon data-icon="inline-start" />
                      Delete
                    </Button>
                  </ItemActions>
                </Item>
              ))}
            </ItemGroup>
          )}
          <form
            id={FORM}
            onSubmit={(e) => {
              e.preventDefault()
              save()
            }}
          >
            <FieldSet>
              <FieldLegend variant="label">{f.id ? 'Change the formula' : 'New formula'}</FieldLegend>
              <FieldGroup className="sm:grid sm:grid-cols-[1fr_2fr] sm:items-start">
                <Field>
                  <FieldLabel htmlFor="grid-formula-caption">Caption</FieldLabel>
                  <Input id="grid-formula-caption" value={f.caption} maxLength={60} onChange={(e) => set({ caption: e.target.value })} />
                </Field>
                <Field data-invalid={bad ? true : undefined}>
                  <FieldLabel htmlFor="grid-formula-expr">Expression</FieldLabel>
                  <Input
                    id="grid-formula-expr"
                    className={EXPRESSION}
                    placeholder="[MTM] * 100 / [Margin]"
                    value={f.expr}
                    maxLength={1000}
                    aria-invalid={bad ? true : undefined}
                    aria-describedby="grid-formula-help"
                    onChange={(e) => set({ expr: e.target.value })}
                  />
                  {bad ? (
                    <FieldError id="grid-formula-help">
                      {bad.message.charAt(0).toUpperCase() + bad.message.slice(1)}, at character {bad.pos + 1}
                    </FieldError>
                  ) : (
                    <FieldDescription id="grid-formula-help">
                      {check?.ok
                        ? `Works. Uses ${check.refs.map((r) => `[${r}]`).join(', ') || 'no column'}.`
                        : 'Column names in square brackets; + - * / ( ), comparisons, and abs, min, max, round, if. A blank gives a blank.'}
                    </FieldDescription>
                  )}
                </Field>
                <Field className="sm:col-span-2">
                  <FieldLabel htmlFor="grid-formula-rollup">On groups and totals</FieldLabel>
                  <SelectField id="grid-formula-rollup" className="w-48" value={rollup.value} onValueChange={(v) => set({ rollup: v as FormulaRollup })} options={ROLLUPS} />
                  <FieldDescription>{rollup.hint}</FieldDescription>
                </Field>
              </FieldGroup>
            </FieldSet>
          </form>
        </DialogBody>
        <DialogFooter>
          {f.id && (
            <Button variant="outline" onClick={() => setF(NEW)}>
              Cancel
            </Button>
          )}
          <Button type="submit" form={FORM} disabled={!check?.ok || !f.caption.trim()}>
            {f.id ? 'Save the formula' : 'Add the column'}
          </Button>
        </DialogFooter>
      </DialogFrame>
    </Dialog>
  )
}
