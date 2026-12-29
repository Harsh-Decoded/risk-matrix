// One scenario: how far prices and volatilities move, and the underlyings that move in their own way.
import { useEffect, useMemo, useRef, useState } from 'react'
import { PlusIcon, XIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Field, FieldDescription, FieldError, FieldLabel, FieldLegend, FieldSet } from '@/components/ui/field'
import { FormDialog } from '@/components/app/FormDialog'
import { AmountField, ComboField, TextField, TileField } from '@/components/app/form'
import { overtakenBy } from '@/lib/deskLines'
import { faultOf, toTheField } from '@/lib/server/change'
import { presentLine, useLineChange } from '@/lib/server/deskLines'
import { useUnderlyings } from '@/lib/server/underlyings'
import { toast } from '@/lib/toast'
import type { LineDialogProps } from '@/workspace/DeskLinesTab'
import { draftOf, lineOf, scenarioInWords, scenarioKey, scenarioName, type Draft, type OwnMove } from './lines'

const FORM = 'scenario'
const boxOf = (field: string) => `${FORM}-${field}`
const FIELDS = ['name', 'price', 'volatility', 'own']
const YES_OR_NO = [
  { value: 'yes', label: 'Yes' },
  { value: 'no', label: 'No' },
] as const
const NEW_MOVE: OwnMove = { symbol: '', price: '', volatility: '' }

export function ScenarioDialog({ line, lines, onClose }: LineDialogProps) {
  const [draft, setDraft] = useState<Draft>(() => draftOf(line))
  const save = useLineChange('/api/scenarios', ({ now }) => {
    toast.push({ tone: 'info', title: `Saved ${scenarioName(now!)}`, body: 'The analysis has it from now on.' })
    onClose()
  })
  const { isLate, present } = presentLine(save.error, line, lines, scenarioKey)
  const faultAt = (field: keyof Draft) => faultOf(save.error, field)
  const change = (to: Partial<Draft>) => {
    setDraft((now) => ({ ...now, ...to }))
    if (Object.keys(to).some((field) => faultAt(field as keyof Draft) !== null)) save.reset()
  }

  return (
    <FormDialog
      id={FORM}
      className="sm:max-w-2xl"
      title={line ? `Change ${scenarioName(line)}` : 'New scenario'}
      description="Prices and volatilities move at once, from where they are at that moment."
      save={save}
      failed="The scenario was not saved"
      fields={FIELDS}
      overtaken={isLate ? overtakenBy(present, 'scenario', scenarioInWords) : undefined}
      onSubmit={() => save.mutate({ was: present, now: lineOf(draft) }, { onError: toTheField(FORM) })}
      onClose={onClose}
    >
      <div className="grid gap-4 sm:grid-cols-2">
        <TextField id={boxOf('name')} label="Name" hint="Stands above its column, with the move of the price" fault={faultAt('name')} autoFocus value={draft.name} onChange={(e) => change({ name: e.target.value })} />
        <TileField label="Counts in the worst case" value={draft.counts ? 'yes' : 'no'} options={YES_OR_NO} onChange={(counts) => change({ counts: counts === 'yes' })} />
        <AmountField id={boxOf('price')} label="Price" hint="In percent, such as -10 for a fall" fault={faultAt('price')} value={draft.price} onChange={(e) => change({ price: e.target.value })} />
        <AmountField id={boxOf('volatility')} label="Volatility" hint="In percent of itself: 20 makes 15% of it 18%" fault={faultAt('volatility')} value={draft.volatility} onChange={(e) => change({ volatility: e.target.value })} />
      </div>
      <OwnMoves moves={draft.own} fault={faultAt('own')} onChange={(own) => change({ own })} />
    </FormDialog>
  )
}

function OwnMoves({ moves, fault, onChange }: { moves: readonly OwnMove[]; fault: string | null; onChange: (moves: OwnMove[]) => void }) {
  const underlyings = useUnderlyings().data?.underlyings
  const choices = useMemo(() => (underlyings ?? []).map((u) => ({ value: u.symbol, label: u.symbol })), [underlyings])
  const set = (at: number, to: Partial<OwnMove>) => onChange(moves.map((m, i) => (i === at ? { ...m, ...to } : m)))
  const add = useRef<HTMLButtonElement>(null)
  const list = useRef<HTMLFieldSetElement>(null)
  const before = useRef(moves.length)
  useEffect(() => {
    // a new line is for typing, and the button of a removed one takes the focus with it
    if (moves.length > before.current) list.current?.querySelector<HTMLElement>('[data-move]:last-of-type input')?.focus()
    if (moves.length < before.current) add.current?.focus()
    before.current = moves.length
  }, [moves.length])
  // the first box has the name that a refusal of the whole field puts the focus on
  const box = (i: number) => (i === 0 ? boxOf('own') : `${boxOf('own')}-${i}`)
  return (
    <FieldSet ref={list} data-invalid={fault !== null || undefined}>
      <FieldLegend variant="label">Underlyings with their own move</FieldLegend>
      {moves.length === 0 && <FieldDescription>Without any, all underlyings move alike.</FieldDescription>}
      {moves.map((m, i) => (
        // a line has nothing of its own until something is picked
        <div key={i} data-move className="grid grid-cols-[1fr_7rem_7rem_auto] items-end gap-2">
          <Field>
            <FieldLabel htmlFor={box(i)}>Underlying</FieldLabel>
            <ComboField id={box(i)} placeholder="Type a part of its name" value={m.symbol} options={choices} onValueChange={(symbol) => set(i, { symbol })} />
          </Field>
          <AmountField id={`${box(i)}-price`} label="Price" value={m.price} onChange={(e) => set(i, { price: e.target.value })} />
          <AmountField id={`${box(i)}-volatility`} label="Volatility" value={m.volatility} onChange={(e) => set(i, { volatility: e.target.value })} />
          <Button type="button" variant="ghost" size="icon" aria-label={`Remove ${m.symbol || 'this line'}`} onClick={() => onChange(moves.filter((_, at) => at !== i))}>
            <XIcon />
          </Button>
        </div>
      ))}
      {fault && <FieldError>{fault}</FieldError>}
      <Button ref={add} type="button" variant="outline" size="sm" className="w-fit" onClick={() => onChange([...moves, NEW_MOVE])}>
        <PlusIcon data-icon="inline-start" />
        Add underlying
      </Button>
    </FieldSet>
  )
}
