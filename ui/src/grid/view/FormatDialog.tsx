// The Format dialog of one column: how its figures read (decimals, unit, digit grouping, negatives, zero, plus sign),
// what they do when they change (a short flash, a colour kept until the next change, nothing, and its colour each way),
// its colour, alignment and weight, a bar or a colour scale over its values, a colour per word, and its style rules
// (when a condition on the column holds, the cell or the whole row takes a tone, a ground or bold). A sample line shows
// the result as it is set. Every colour is a theme colour. Nothing reaches the grid until Apply.
import { useMemo, useState } from 'react'
import { PlusIcon, Trash2Icon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldError, FieldGroup, FieldLabel, FieldLegend, FieldSet } from '@/components/ui/field'
import { Item } from '@/components/ui/item'
import { Switch } from '@/components/ui/switch'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { SelectField } from '@/components/app/form'
import { Note } from '@/components/app/text'
import { filterKindOf } from '@/grid/core/gridColumn'
import { condProblem, type Cond, type Scalar } from '@/lib/filters'
import { cn } from '@/lib/utils'
import { cellText, ownChange, shownDecimals, toneOf, type Col } from '../core/columns'
import type { ChangeEffect } from '../core/flashes'
import { DEFAULT_NUMBER_FORMAT } from '../core/numberFormat'
import { blankCond, CHANGE_TONES, TONES, TONE_WORDS, WHOLE_ROW, type ChangeFormat, type ChangeTone, type ColumnFormat, type StyleRule, type Tone } from '../core/styles'
import { CondLine } from './CondLine'
import { BOLD, SAMPLE_FIGURE, TONE_DOT_CLASS, TONE_GROUND_CLASS, TONE_SWATCH, TONE_TEXT_CLASS, toneTextClass } from './look'
import type { AnyCol } from './tableView'

const NONE = 'none'
const DEFAULT = 'default'
const toneOption = (t: Tone) => ({
  value: t,
  label: (
    <span className="flex items-center gap-1.5">
      <span aria-hidden className={cn(TONE_SWATCH, TONE_DOT_CLASS[t])} />
      {TONE_WORDS[t]}
    </span>
  ),
})
const toneOptions = [{ value: NONE, label: 'None' }, ...TONES.map(toneOption)]
const changeToneOptions = CHANGE_TONES.map(toneOption)
const CHANGE_WORDS: Record<ChangeEffect, string> = { flash: 'Short flash', stay: 'Stays until next change', off: 'Nothing' }
const pick = <T extends string>(v: string, fallback: T | undefined): T | undefined => (v === DEFAULT || v === NONE ? fallback : (v as T))

export function FormatDialog({
  col,
  samples,
  words,
  rules,
  onApply,
  onClose,
}: {
  col: AnyCol
  /** figures of the column now in the grid, for the sample line */
  samples: readonly number[]
  /** the column's words now in the grid (word colours) */
  words: readonly string[]
  /** the table's rules on this column (its cells, or rows when it holds) */
  rules: readonly StyleRule[]
  onApply: (format: ColumnFormat | undefined, rules: StyleRule[]) => void
  onClose: () => void
}) {
  const [f, setF] = useState<ColumnFormat>(() => ({ ...col.format }))
  const [list, setList] = useState<StyleRule[]>(() => rules.map((r) => ({ ...r })))
  const figures = col.kind === 'number' || col.kind === 'int'
  const words2 = useMemo(() => [...new Set(words)].slice(0, 30), [words])
  const set = (patch: Partial<ColumnFormat>) =>
    setF((x) => {
      const next: ColumnFormat = { ...x, ...patch }
      for (const k of Object.keys(next) as (keyof ColumnFormat)[]) if (next[k] === undefined) delete next[k]
      return next
    })
  // what the figures do when they change: the column's own unless picked here
  const own = ownChange(col.source)
  const effect = f.changes?.effect ?? own
  const setChanges = (patch: ChangeFormat) => {
    const next: ChangeFormat = { ...f.changes, ...patch }
    for (const k of Object.keys(next) as (keyof ChangeFormat)[]) if (next[k] === undefined) delete next[k]
    set({ changes: Object.keys(next).length ? next : undefined })
  }
  // the sample: the column as it would show with this format
  const preview: Col<unknown> = useMemo(() => {
    const unit = f.unit ?? 'rupees'
    const decimals = shownDecimals(col.kind, unit, col.source.decimals, f.decimals)
    return {
      ...col,
      decimals,
      number: { ...DEFAULT_NUMBER_FORMAT, decimals, unit, grouping: f.grouping ?? 'indian', negative: f.negative ?? 'minus', zero: f.zero ?? 'zero', plus: f.plus ?? false },
      colour: f.colour === 'pnl' ? 'pnl' : f.colour === 'none' || f.colour === 'live' ? null : (col.source.colour ?? null),
      live: f.colour === 'live' || ((f.colour ?? 'auto') === 'auto' && !!col.source.live && !col.source.colour),
    }
  }, [col, f])
  const sample = samples.length ? [Math.max(...samples.slice(0, 2000)), Math.min(...samples.slice(0, 2000)), 0] : [1234567.891, -98765.4, 0]
  const kind = filterKindOf(col.kind)
  const addRule = () => setList((l) => [...l, { id: `r${Date.now().toString(36)}${l.length}`, column: col.id, when: { field: col.id, op: kind === 'number' ? 'lt' : 'equals', value: '' as Scalar }, ground: 'loss' }])
  // once Apply was pressed, a rule written only in part says what it lacks (a rule with nothing typed is left out)
  const [checked, setChecked] = useState(false)
  const problemOf = (r: StyleRule) => (blankCond(r.when) ? null : condProblem(r.when, kind))

  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogFrame className="sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>Format {col.header}</DialogTitle>
          <DialogDescription>How this column reads in this table. Colours follow the theme.</DialogDescription>
        </DialogHeader>
        <DialogBody>
          <Item variant="outline" size="sm" className="gap-4">
            <Note>Sample</Note>
            {figures ? (
              sample.map((v, i) => (
                <span key={i} className={cn(SAMPLE_FIGURE, toneTextClass(toneOf(preview, v)), f.bold && BOLD)}>
                  {cellText(preview, v)}
                </span>
              ))
            ) : (
              <span className={cn(f.bold && BOLD)}>{words2[0] ?? 'Text'}</span>
            )}
          </Item>
          {figures && (
            <FieldSet>
              <FieldLegend variant="label">Figures</FieldLegend>
              <FieldGroup className="grid grid-cols-2 gap-3">
                <Field>
                  <FieldLabel>Decimals</FieldLabel>
                  <SelectField
                    value={f.decimals === undefined ? DEFAULT : String(f.decimals)}
                    options={[{ value: DEFAULT, label: `Column's own (${shownDecimals(col.kind, f.unit ?? 'rupees', col.source.decimals, undefined)})` }, ...[0, 1, 2, 3, 4, 6].map((d) => ({ value: String(d), label: String(d) }))]}
                    onValueChange={(v) => set({ decimals: v === DEFAULT ? undefined : Number(v) })}
                    aria-label="Decimals"
                  />
                </Field>
                <Field>
                  <FieldLabel>Show in</FieldLabel>
                  <SelectField
                    value={f.unit ?? 'rupees'}
                    options={[
                      { value: 'rupees', label: 'Rupees' },
                      { value: 'thousands', label: 'Thousands' },
                      { value: 'lakhs', label: 'Lakhs' },
                      { value: 'crores', label: 'Crores' },
                      { value: 'short', label: 'Short (Cr, L, K)' },
                    ]}
                    onValueChange={(v) => set({ unit: v === 'rupees' ? undefined : (v as ColumnFormat['unit']) })}
                    aria-label="Show in"
                  />
                </Field>
                <Field>
                  <FieldLabel>Digit grouping</FieldLabel>
                  <SelectField
                    value={f.grouping ?? 'indian'}
                    options={[
                      { value: 'indian', label: 'Indian 12,34,567' },
                      { value: 'international', label: 'International 1,234,567' },
                      { value: 'none', label: 'None 1234567' },
                    ]}
                    onValueChange={(v) => set({ grouping: v === 'indian' ? undefined : (v as ColumnFormat['grouping']) })}
                    aria-label="Digit grouping"
                  />
                </Field>
                <Field>
                  <FieldLabel>Negatives</FieldLabel>
                  <SelectField
                    value={f.negative ?? 'minus'}
                    options={[
                      { value: 'minus', label: '-1,234' },
                      { value: 'brackets', label: '(1,234)' },
                    ]}
                    onValueChange={(v) => set({ negative: v === 'minus' ? undefined : 'brackets' })}
                    aria-label="Negatives"
                  />
                </Field>
                <Field>
                  <FieldLabel>Zero shows as</FieldLabel>
                  <SelectField
                    value={f.zero ?? 'zero'}
                    options={[
                      { value: 'zero', label: '0' },
                      { value: 'dash', label: 'A dash' },
                      { value: 'blank', label: 'Nothing' },
                    ]}
                    onValueChange={(v) => set({ zero: v === 'zero' ? undefined : (v as ColumnFormat['zero']) })}
                    aria-label="Zero shows as"
                  />
                </Field>
                <Field orientation="horizontal">
                  <Switch checked={!!f.plus} onCheckedChange={(on) => set({ plus: on || undefined })} aria-label="Plus sign on gains" />
                  <FieldLabel>Plus sign on gains</FieldLabel>
                </Field>
                <Field>
                  <FieldLabel>Bar under the figure</FieldLabel>
                  <SelectField value={f.bar ?? NONE} options={toneOptions} onValueChange={(v) => set({ bar: pick<Tone>(v, undefined) })} aria-label="Bar under the figure" />
                </Field>
                <Field>
                  <FieldLabel>Ground follows the figure</FieldLabel>
                  <SelectField
                    value={f.scale ?? NONE}
                    options={[
                      { value: NONE, label: 'No' },
                      { value: 'gain-loss', label: 'Green gains, red losses' },
                      { value: 'heat', label: 'Green low to red high' },
                    ]}
                    onValueChange={(v) => set({ scale: pick<'gain-loss' | 'heat'>(v, undefined) })}
                    aria-label="Ground follows the figure"
                  />
                </Field>
              </FieldGroup>
            </FieldSet>
          )}
          {figures && (
            <FieldSet>
              <FieldLegend variant="label">When the figure changes</FieldLegend>
              <FieldGroup className="grid grid-cols-2 gap-3">
                <Field className="col-span-2">
                  <FieldLabel>It shows</FieldLabel>
                  <SelectField
                    value={f.changes?.effect ?? DEFAULT}
                    options={[{ value: DEFAULT, label: `Column's own (${CHANGE_WORDS[own].toLowerCase()})` }, ...(Object.keys(CHANGE_WORDS) as ChangeEffect[]).map((e) => ({ value: e, label: CHANGE_WORDS[e] }))]}
                    onValueChange={(v) => setChanges({ effect: v === DEFAULT ? undefined : (v as ChangeEffect) })}
                    aria-label="When the figure changes it shows"
                  />
                </Field>
                <Field data-disabled={effect === 'off' || undefined}>
                  <FieldLabel>Going up</FieldLabel>
                  <SelectField value={f.changes?.up ?? 'gain'} options={changeToneOptions} disabled={effect === 'off'} onValueChange={(v) => setChanges({ up: v === 'gain' ? undefined : (v as ChangeTone) })} aria-label="Colour going up" />
                </Field>
                <Field data-disabled={effect === 'off' || undefined}>
                  <FieldLabel>Going down</FieldLabel>
                  <SelectField value={f.changes?.down ?? 'loss'} options={changeToneOptions} disabled={effect === 'off'} onValueChange={(v) => setChanges({ down: v === 'loss' ? undefined : (v as ChangeTone) })} aria-label="Colour going down" />
                </Field>
              </FieldGroup>
            </FieldSet>
          )}
          <FieldSet>
            <FieldLegend variant="label">Look</FieldLegend>
            <FieldGroup className="grid grid-cols-2 gap-3">
              <Field>
                <FieldLabel>Colour</FieldLabel>
                <SelectField
                  value={f.colour ?? 'auto'}
                  options={[
                    { value: 'auto', label: "Column's own" },
                    { value: 'pnl', label: 'Green gains, red losses' },
                    { value: 'live', label: 'Live (accent)' },
                    { value: 'none', label: 'Plain' },
                  ]}
                  onValueChange={(v) => set({ colour: v === 'auto' ? undefined : (v as ColumnFormat['colour']) })}
                  aria-label="Colour"
                />
              </Field>
              <Field>
                <FieldLabel>Align</FieldLabel>
                <SelectField
                  value={f.align ?? 'auto'}
                  options={[
                    { value: 'auto', label: "Column's own" },
                    { value: 'left', label: 'Left' },
                    { value: 'center', label: 'Centre' },
                    { value: 'right', label: 'Right' },
                  ]}
                  onValueChange={(v) => set({ align: v === 'auto' ? undefined : (v as ColumnFormat['align']) })}
                  aria-label="Align"
                />
              </Field>
              <Field orientation="horizontal">
                <Switch checked={!!f.bold} onCheckedChange={(on) => set({ bold: on || undefined })} aria-label="Bold" />
                <FieldLabel>Bold</FieldLabel>
              </Field>
            </FieldGroup>
          </FieldSet>
          {!figures && words2.length > 0 && (
            <FieldSet>
              <FieldLegend variant="label">Colour of each word</FieldLegend>
              <FieldGroup className="grid grid-cols-2 gap-2">
                {words2.map((w) => (
                  <Field key={w} orientation="horizontal">
                    <FieldLabel className={cn('min-w-0 flex-1 truncate', f.values?.[w] && TONE_TEXT_CLASS[f.values[w]!])}>{w}</FieldLabel>
                    <SelectField
                      size="sm"
                      value={f.values?.[w] ?? NONE}
                      options={toneOptions}
                      onValueChange={(v) => {
                        const values = { ...f.values }
                        if (v === NONE) delete values[w]
                        else values[w] = v as Tone
                        set({ values: Object.keys(values).length ? values : undefined })
                      }}
                      aria-label={`Colour of ${w}`}
                    />
                  </Field>
                ))}
              </FieldGroup>
            </FieldSet>
          )}
          <FieldSet>
            <FieldLegend variant="label">Style when</FieldLegend>
            <FieldGroup className="gap-3">
              {list.map((r, i) => (
                <Item key={r.id} variant="outline" size="xs" className={cn('grid gap-2 p-2', r.ground && TONE_GROUND_CLASS[r.ground])}>
                  <CondLine
                    field={col.id}
                    kind={kind}
                    caption={col.header}
                    cond={blankCond(r.when) ? undefined : r.when}
                    onChange={(c: Cond | null) => setList((l) => l.map((x, j) => (j === i ? { ...x, when: c ?? { field: col.id, op: x.when.op, value: '' as Scalar } } : x)))}
                  />
                  <div className="flex flex-wrap items-center gap-3">
                    <SelectField size="sm" value={r.text ?? NONE} options={toneOptions} onValueChange={(v) => setList((l) => l.map((x, j) => (j === i ? { ...x, text: pick<Tone>(v, undefined) } : x)))} aria-label="Text colour" />
                    <SelectField size="sm" value={r.ground ?? NONE} options={toneOptions} onValueChange={(v) => setList((l) => l.map((x, j) => (j === i ? { ...x, ground: pick<Tone>(v, undefined) } : x)))} aria-label="Ground colour" />
                    <Field orientation="horizontal" className="w-auto">
                      <Checkbox checked={!!r.bold} onCheckedChange={(on) => setList((l) => l.map((x, j) => (j === i ? { ...x, bold: on === true || undefined } : x)))} aria-label="Bold" />
                      <FieldLabel>Bold</FieldLabel>
                    </Field>
                    <Field orientation="horizontal" className="w-auto">
                      <Checkbox
                        checked={r.column === WHOLE_ROW}
                        onCheckedChange={(on) => setList((l) => l.map((x, j) => (j === i ? { ...x, column: on === true ? WHOLE_ROW : col.id } : x)))}
                        aria-label="Whole row"
                      />
                      <FieldLabel>Whole row</FieldLabel>
                    </Field>
                    <Button variant="ghost" size="icon-xs" className="ml-auto" aria-label="Remove this rule" onClick={() => setList((l) => l.filter((_, j) => j !== i))}>
                      <Trash2Icon />
                    </Button>
                  </div>
                  {checked && problemOf(r) && <FieldError>Finish or remove this rule: {problemOf(r)}</FieldError>}
                </Item>
              ))}
              <Button variant="outline" size="sm" className="w-fit" onClick={addRule}>
                <PlusIcon data-icon="inline-start" />
                Add a rule
              </Button>
            </FieldGroup>
          </FieldSet>
        </DialogBody>
        <DialogFooter>
          <Button
            variant="ghost"
            onClick={() => {
              onApply(undefined, [])
              onClose()
            }}
          >
            Back to the column's own
          </Button>
          <DialogClose render={<Button variant="outline" />}>Cancel</DialogClose>
          <Button
            onClick={() => {
              // a rule whose condition is still empty is left out; one written in part is never saved (it would match nothing)
              const kept = list.filter((r) => !blankCond(r.when))
              if (kept.some((r) => problemOf(r) !== null)) {
                setChecked(true)
                return
              }
              onApply(Object.keys(f).length ? f : undefined, kept)
              onClose()
            }}
          >
            Apply
          </Button>
        </DialogFooter>
      </DialogFrame>
    </Dialog>
  )
}
