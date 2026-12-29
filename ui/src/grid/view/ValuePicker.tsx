// Multi-select value list: the distinct values of the column in the loaded rows, with a search box and Select all
// (design system FilterBuilder: "multi-select value pickers from the loaded domain"). Used by the header filter's value
// list and by the filter builder's "includes" operand (wording "includes / excludes"). Each value has a check box
// and the values run in two columns; the arrow keys still walk them in reading order, Enter / a click ticks.
import { useMemo, useState } from 'react'
import { Checkbox } from '@/components/ui/checkbox'
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList, CommandSeparator } from '@/components/ui/command'
import { fmtInt } from '@/lib/format'
import type { Scalar } from '@/lib/filters'
import { VALUE_COLUMNS, VALUE_LIST, VALUE_LIST_ITEMS } from './look'

/** How a value reads in the list: as the column shows it (`format`), a blank as "(blank)". */
export type ValueLabel = (v: Scalar) => string
const plain: ValueLabel = (v) => String(v)
const labelOf = (v: Scalar, format: ValueLabel) => (String(v) === '' ? '(blank)' : format(v))

/** The values a search shows: those whose shown text holds the search, ignoring case. */
export function searchValues(domain: readonly Scalar[], search: string, format: ValueLabel = plain): Scalar[] {
  const n = search.trim().toLowerCase()
  return n ? domain.filter((v) => labelOf(v, format).toLowerCase().includes(n)) : [...domain]
}

/** Select all over the shown values: ticks them all, or unticks them all when every one is already ticked. */
export function selectShown(values: readonly Scalar[], shown: readonly Scalar[]): Scalar[] {
  const chosen = new Set(values.map(String))
  const allOn = shown.length > 0 && shown.every((v) => chosen.has(String(v)))
  if (allOn) {
    const off = new Set(shown.map(String))
    return values.filter((v) => !off.has(String(v)))
  }
  return [...values, ...shown.filter((v) => !chosen.has(String(v)))]
}

export function ValuePicker({
  domain,
  values,
  onChange,
  format = plain,
}: {
  /** distinct values present in the loaded rows */
  domain: readonly Scalar[]
  values: readonly Scalar[]
  onChange: (values: Scalar[]) => void
  /** the column's own display of a value (dates as 26-Oct-2026, money grouped) */
  format?: ValueLabel
}) {
  const [search, setSearch] = useState('')
  const chosen = useMemo(() => new Set(values.map(String)), [values])
  const shown = useMemo(() => searchValues(domain, search, format), [domain, search, format])
  const allOn = shown.length > 0 && shown.every((v) => chosen.has(String(v)))
  const toggle = (v: Scalar) => {
    const k = String(v)
    onChange(chosen.has(k) ? values.filter((x) => String(x) !== k) : [...values, v])
  }
  return (
    // the list filters itself by plain "contains" (shouldFilter off), so Select all knows what is shown
    <Command className={VALUE_LIST} shouldFilter={false}>
      <CommandInput placeholder="Search values…" value={search} onValueChange={setSearch} />
      <CommandList className={VALUE_LIST_ITEMS}>
        <CommandEmpty>No values</CommandEmpty>
        {shown.length > 0 && (
          <>
            <CommandGroup>
              <CommandItem value="__select_all" onSelect={() => onChange(selectShown(values, shown))} aria-checked={allOn}>
                <Tick checked={allOn} />
                <span className="truncate">{search.trim() ? `Select all shown (${fmtInt(shown.length)})` : `Select all (${fmtInt(domain.length)})`}</span>
              </CommandItem>
            </CommandGroup>
            <CommandSeparator />
          </>
        )}
        <CommandGroup heading={`${fmtInt(values.length)} of ${fmtInt(domain.length)} ticked`} className={VALUE_COLUMNS}>
          {shown.map((v) => (
            <CommandItem key={String(v)} value={String(v)} onSelect={() => toggle(v)} aria-checked={chosen.has(String(v))} title={labelOf(v, format)}>
              <Tick checked={chosen.has(String(v))} />
              <span className="truncate">{labelOf(v, format)}</span>
            </CommandItem>
          ))}
        </CommandGroup>
      </CommandList>
    </Command>
  )
}

/** A value's check box: shows the tick only; the list item takes the click and the keys (one Tab stop, the search). */
const Tick = ({ checked }: { checked: boolean }) => <Checkbox checked={checked} tabIndex={-1} aria-hidden />

/** Distinct values of one field across rows, sorted; capped so a 50k-row book stays responsive. */
export function domainOf(values: Iterable<unknown>, cap = 500): Scalar[] {
  const set = new Set<Scalar>()
  for (const v of values) {
    if (typeof v === 'string' || typeof v === 'number') set.add(v)
    if (set.size >= cap) break
  }
  return [...set].sort((a, b) => (typeof a === 'number' && typeof b === 'number' ? a - b : String(a).localeCompare(String(b))))
}
