// Form helpers that the grid and the pages share, on stock shadcn components (Field, Base UI Select, Combobox).
import { CheckIcon } from 'lucide-react'
import type { ComponentProps, ReactNode } from 'react'
import {
  Combobox,
  ComboboxChip,
  ComboboxChips,
  ComboboxChipsInput,
  ComboboxContent,
  ComboboxEmpty,
  ComboboxInput,
  ComboboxItem,
  ComboboxList,
  ComboboxTrigger,
  useComboboxAnchor,
} from '@/components/ui/combobox'
import { Field, FieldDescription, FieldError, FieldLabel, FieldLegend, FieldSet } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { InputGroupAddon, InputGroupButton } from '@/components/ui/input-group'
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'

export type Option = { value: string; label: ReactNode; disabled?: boolean }

/** A box for one line of text, with its label, a hint and what is wrong with it. */
export function TextField({ id, label, hint, fault, ...input }: { id: string; label: string; hint?: ReactNode; fault?: string | null } & ComponentProps<'input'>) {
  const isWrong = Boolean(fault) || undefined
  return (
    <Field data-invalid={isWrong}>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      <Input id={id} autoComplete="off" aria-invalid={isWrong} aria-describedby={hint ? `${id}-hint` : undefined} {...input} />
      {hint && <FieldDescription id={`${id}-hint`}>{hint}</FieldDescription>}
      {fault && <FieldError>{fault}</FieldError>}
    </Field>
  )
}

/** The same for an amount. */
export function AmountField({ className = '', ...field }: ComponentProps<typeof TextField>) {
  return <TextField inputMode="decimal" className={`text-right font-mono ${className}`} {...field} />
}

/** "" is a real choice ("All segments"); it travels under this value inside the Select. */
const EMPTY = '__empty__'

/** A single-value select over a fixed option list (Base UI Select; `items` lets the trigger show the label). */
export function SelectField({
  value,
  onValueChange,
  options,
  placeholder,
  id,
  size = 'default',
  className,
  disabled,
  'aria-label': ariaLabel,
}: {
  value: string
  onValueChange: (v: string) => void
  options: readonly Option[]
  placeholder?: string
  id?: string
  size?: 'sm' | 'default'
  className?: string
  disabled?: boolean
  'aria-label'?: string
}) {
  const items = options.map((o) => ({ value: o.value === '' ? EMPTY : o.value, label: o.label }))
  // "" is a choice only when an option carries it; otherwise it means nothing picked yet, and the placeholder shows
  const hasBlank = options.some((o) => o.value === '')
  return (
    <Select
      items={items}
      value={value === '' ? (hasBlank ? EMPTY : null) : value}
      onValueChange={(v) => onValueChange(v === EMPTY || v == null ? '' : String(v))}
      disabled={disabled}
    >
      <SelectTrigger id={id} size={size} className={className} aria-label={ariaLabel}>
        <SelectValue placeholder={placeholder} />
      </SelectTrigger>
      {/* the list opens below the select: laid over it (the current item on the trigger), a mouse release on the
          trigger picks that item again and the list shuts at once */}
      <SelectContent alignItemWithTrigger={false}>
        <SelectGroup>
          {options.map((o) => (
            <SelectItem key={o.value} value={o.value === '' ? EMPTY : o.value} disabled={o.disabled}>
              {o.label}
            </SelectItem>
          ))}
        </SelectGroup>
      </SelectContent>
    </Select>
  )
}

export type ComboOption = { value: string; label: string }

/** Codes with their names, as options. */
export const choicesOf = (names: readonly { code: string; name: string }[] | undefined): ComboOption[] => (names ?? []).map((n) => ({ value: n.code, label: `${n.code} · ${n.name}` }))

/**
 * A searchable pick from a long list, the stock Base UI combobox: type to narrow, arrows to move, Enter to pick, Esc to
 * close. `value` '' = nothing picked; with `resetOnPick` the box empties after each pick (an "Add …" picker). With
 * `onInputValueChange` the caller finds the options for what is typed (a server search): the box then shows `options`
 * as given. `required`: the pick cannot be emptied, so Esc is left to the window the box sits in (the stock box keeps
 * it, to empty itself).
 */
export function ComboField({
  value,
  options,
  onValueChange,
  placeholder,
  empty = 'Nothing matches',
  resetOnPick,
  required,
  onInputValueChange,
  disabled,
  className,
  id,
  'aria-label': ariaLabel,
}: {
  id?: string
  value: string
  options: readonly ComboOption[]
  onValueChange: (v: string) => void
  placeholder?: string
  empty?: string
  resetOnPick?: boolean
  required?: boolean
  onInputValueChange?: (typed: string) => void
  disabled?: boolean
  className?: string
  'aria-label'?: string
}) {
  const selected = resetOnPick ? null : (options.find((o) => o.value === value) ?? null)
  const remote = onInputValueChange ? { filter: null, onInputValueChange: (typed: string) => onInputValueChange(typed) } : {}
  return (
    <Combobox
      {...remote}
      // the first match is lit while typing, so Enter picks it without an arrow press first
      autoHighlight
      disabled={disabled}
      items={options as ComboOption[]}
      value={selected}
      onValueChange={(o: ComboOption | null, change) => {
        if (o || !required) onValueChange(o?.value ?? '')
        else change.allowPropagation()
      }}
      itemToStringLabel={(o: ComboOption) => o.label}
      isItemEqualToValue={(a: ComboOption, b: ComboOption) => a.value === b.value}
    >
      <ComboboxInput id={id} placeholder={placeholder} aria-label={ariaLabel} className={className} disabled={disabled} showTrigger={false}>
        {/* for the mouse only: the arrows open the list from the box, so Tab goes on to the next field */}
        <InputGroupAddon align="inline-end">
          <InputGroupButton size="icon-xs" variant="ghost" render={<ComboboxTrigger />} tabIndex={-1} aria-label="Show the list" disabled={disabled} />
        </InputGroupAddon>
      </ComboboxInput>
      <ComboboxContent>
        <ComboboxEmpty>{empty}</ComboboxEmpty>
        <ComboboxList>
          {(o: ComboOption) => (
            <ComboboxItem key={o.value} value={o}>
              {o.label}
            </ComboboxItem>
          )}
        </ComboboxList>
      </ComboboxContent>
    </Combobox>
  )
}

/**
 * Several picks from a long list, each as a chip in the box. Backspace takes the last one back. Opened by typing, so that
 * Tab goes past the box without a list over the fields below.
 */
export function ManyField({ id, label, hint, fault, values, options, onChange, disabled }: { id: string; label: string; hint?: ReactNode; fault?: string | null; values: readonly string[]; options: readonly ComboOption[]; onChange: (values: string[]) => void; disabled?: boolean }) {
  const anchor = useComboboxAnchor()
  const isWrong = Boolean(fault) || undefined
  // what is picked stays, also while the list is still loading or no longer has it
  const picked = values.map((value) => options.find((o) => o.value === value) ?? { value, label: value })
  return (
    <Field data-invalid={isWrong} data-disabled={disabled || undefined}>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      <Combobox
        multiple
        autoHighlight
        disabled={disabled}
        items={options as ComboOption[]}
        value={picked}
        onValueChange={(now: ComboOption[]) => onChange(now.map((o) => o.value))}
        itemToStringLabel={(o: ComboOption) => o.label}
        isItemEqualToValue={(a: ComboOption, b: ComboOption) => a.value === b.value}
      >
        <ComboboxChips ref={anchor}>
          {picked.map((o) => (
            <ComboboxChip key={o.value} aria-label={o.label}>
              {o.value}
            </ComboboxChip>
          ))}
          <ComboboxChipsInput id={id} aria-invalid={isWrong} aria-describedby={hint ? `${id}-hint` : undefined} />
        </ComboboxChips>
        <ComboboxContent anchor={anchor}>
          <ComboboxEmpty>Nothing matches</ComboboxEmpty>
          <ComboboxList>
            {(o: ComboOption) => (
              <ComboboxItem key={o.value} value={o}>
                {o.label}
              </ComboboxItem>
            )}
          </ComboboxList>
        </ComboboxContent>
      </Combobox>
      {hint && <FieldDescription id={`${id}-hint`}>{hint}</FieldDescription>}
      {fault && <FieldError>{fault}</FieldError>}
    </Field>
  )
}

/**
 * Pick one of a few as a row of tiles (a setting with short choices: 90 | 100 | 110 | 125 %): no borders, a light track
 * of the text colour, the picked tile solid primary (the selected page's colour in the sidebar). Always one picked:
 * pressing the picked tile again keeps it. Arrows move between tiles, Space / Enter picks.
 */
export function TileField<T extends string>({ label, hint, value, options, onChange }: { label: string; hint?: string; value: T; options: readonly { value: T; label: string }[]; onChange: (v: T) => void }) {
  return (
    <FieldSet>
      <FieldLegend variant="label">{label}</FieldLegend>
      <ToggleGroup
        spacing={0.5}
        aria-label={label}
        value={[value]}
        onValueChange={(v: string[]) => v[0] !== undefined && onChange(v[0] as T)}
        className="w-full rounded-lg bg-foreground/6 p-0.5"
      >
        {options.map((o) => (
          <ToggleGroupItem
            key={o.value}
            value={o.value}
            className="flex-1 text-muted-foreground hover:bg-foreground/8 hover:text-foreground aria-pressed:bg-primary aria-pressed:font-medium aria-pressed:text-primary-foreground aria-pressed:hover:bg-primary aria-pressed:hover:text-primary-foreground"
          >
            {o.label}
          </ToggleGroupItem>
        ))}
      </ToggleGroup>
      {hint && <FieldDescription>{hint}</FieldDescription>}
    </FieldSet>
  )
}

/** Any number out of a few, as tiles that are on or off. Arrows move between them, Space or Enter turns one on or off. */
export function SeveralField({ id, label, fault, values, options, onChange }: { id: string; label: string; fault?: string | null; values: readonly string[]; options: readonly ComboOption[]; onChange: (values: string[]) => void }) {
  return (
    <FieldSet data-invalid={Boolean(fault) || undefined}>
      <FieldLegend variant="label">{label}</FieldLegend>
      <ToggleGroup multiple variant="outline" spacing={1} aria-label={label} value={values} onValueChange={(now) => onChange(now.map(String))} className="flex-wrap">
        {options.map((o, i) => (
          // a refusal puts the focus on the first tile
          <ToggleGroupItem key={o.value} value={o.value} id={i === 0 ? id : undefined} className="aria-pressed:border-primary/60 aria-pressed:bg-primary/15 aria-pressed:text-primary">
            {values.includes(o.value) && <CheckIcon data-icon="inline-start" />}
            {o.label}
          </ToggleGroupItem>
        ))}
      </ToggleGroup>
      {fault && <FieldError>{fault}</FieldError>}
    </FieldSet>
  )
}
