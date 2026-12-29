// A figure column's filter (the funnel of a number column): the column's lowest and highest figure, quick picks
// (Gains, Losses, Zero, Not zero), a range (a two-handle bar over the figures there are, with From and To boxes),
// Top / Bottom N, and up to two more conditions joined by and / or. Every change applies at once; the bar applies when
// a handle is let go. The figures are those of the lines every other filter keeps, in rupees as filters compare them,
// whatever unit the column shows.
import { useId, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import { flushSync } from 'react-dom'
import { PlusIcon, XIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Field, FieldGroup, FieldLabel, FieldTitle } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { Slider } from '@/components/ui/slider'
import { Note } from '@/components/app/text'
import { ToolbarChoice, ToolbarChoiceItem } from '@/components/app/toolbar'
import type { Cond } from '@/lib/filters'
import { PICKS, type NumberParts, type Pick } from '../core/numberFilter'
import { DEFAULT_NUMBER_FORMAT, filterFormat, numberFormatter } from '../core/numberFormat'
import type { ValueEntry } from '../core/valueIndex'
import { CondLine } from './CondLine'
import type { ColumnFilter } from './FilterPopover'
import { RankLine } from './RankLine'

const PICK_WORDS: Record<Pick, string> = { gains: 'Gains', losses: 'Losses', zero: 'Zero', nonzero: 'Not zero' }

/** A number typed in a box (Indian grouping commas allowed); blank or not a number: none. */
const readNumber = (s: string): number | undefined => {
  const t = s.replace(/,/g, '').trim()
  if (!t) return undefined
  const n = Number(t)
  return Number.isFinite(n) ? n : undefined
}

export function NumberFilter({ f, parts, setParts, entries }: { f: ColumnFilter; parts: NumberParts; setParts: (p: NumberParts) => void; entries: readonly ValueEntry[] }) {
  const ids = useId()
  // the figures there are, smallest first, in rupees as the filter compares them
  const figures = useMemo(() => entries.flatMap((e) => (typeof e.value === 'number' ? [e.value] : [])).sort((a, b) => a - b), [entries])
  // they read in rupees whatever unit the column shows them in, the same figures the boxes take
  const rupees = numberFormatter(filterFormat(f.number ?? DEFAULT_NUMBER_FORMAT))
  const count = useMemo(() => entries.reduce((n, e) => (typeof e.value === 'number' ? n + e.count : n), 0), [entries])
  const last = figures.length - 1
  // the bar's handles: the first figure at or above From, the last at or below To
  const at = (v: number | undefined, end: 'from' | 'to') => {
    if (v === undefined) return end === 'from' ? 0 : last
    if (end === 'from') {
      const i = figures.findIndex((x) => x >= v)
      return i < 0 ? last : i
    }
    for (let i = last; i >= 0; i--) if (figures[i]! <= v) return i
    return 0
  }
  const handles = [at(parts.from, 'from'), at(parts.to, 'to')]
  const [dragging, setDragging] = useState<number[] | null>(null)
  const shown = dragging ?? handles
  // the boxes keep what is being typed until Enter or leaving the box
  const [typed, setTyped] = useState<{ from?: string; to?: string }>({})
  const boxText = (end: 'from' | 'to') => {
    if (typed[end] !== undefined) return typed[end]
    if (dragging) return String(figures[dragging[end === 'from' ? 0 : 1]!] ?? '')
    const v = parts[end]
    return v === undefined ? '' : String(v)
  }
  const commitBox = (end: 'from' | 'to') => {
    const t = typed[end]
    if (t === undefined) return
    setTyped((x) => ({ ...x, [end]: undefined }))
    setParts({ ...parts, [end]: readNumber(t) })
  }
  const onBoxKey = (end: 'from' | 'to') => (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Enter') {
      e.preventDefault()
      commitBox(end)
    }
  }
  const [adding, setAdding] = useState(false)
  const more = useRef<HTMLDivElement>(null)
  // the new line's operator takes the focus: Add a condition waits, disabled, until that line holds one (at two lines it
  // goes), and a button that is disabled or gone drops the focus to the page. The line is drawn at once and focused in the
  // same click: later, the window's own focus keeping would already have taken the focus back to itself
  const addLine = () => {
    flushSync(() => setAdding(true))
    ;[...(more.current?.querySelectorAll('[data-cond-line]') ?? [])].at(-1)?.querySelector<HTMLElement>('[role=combobox]')?.focus()
  }
  const setExtra = (i: number, c: Cond | null) => {
    const extras = [...parts.extras]
    if (c) extras[i] = c
    else extras.splice(i, 1)
    // a new condition, once it has its figure, is one of the conditions: no more empty row for it
    if (c && i >= parts.extras.length) setAdding(false)
    setParts({ ...parts, extras })
  }
  const rows = parts.extras.length + (adding && parts.extras.length < 2 ? 1 : 0)

  return (
    <FieldGroup className="gap-3">
      <Note>
        {figures.length
          ? `Lowest ${rupees(figures[0])} · highest ${rupees(figures[last])} · ${count.toLocaleString('en-IN')} ${count === 1 ? 'value' : 'values'}`
          : 'No figures in the lines shown'}
      </Note>
      <ToolbarChoice value={parts.pick ? [parts.pick] : []} onValueChange={(v) => setParts({ ...parts, pick: v[0] as Pick | undefined })} aria-label={`${f.caption}: quick picks`}>
        {PICKS.map((p) => (
          <ToolbarChoiceItem key={p} value={p}>
            {PICK_WORDS[p]}
          </ToolbarChoiceItem>
        ))}
      </ToolbarChoice>
      <Field>
        <FieldTitle id={`${ids}-range`}>Range</FieldTitle>
        {figures.length > 1 && (
          <Slider
            min={0}
            max={last}
            step={1}
            value={shown}
            aria-labelledby={`${ids}-range`}
            onValueChange={(v) => setDragging(Array.isArray(v) ? [...v] : [v])}
            onValueCommitted={(v) => {
              const [a = 0, b = last] = Array.isArray(v) ? v : [v]
              setDragging(null)
              setTyped({})
              setParts({ ...parts, from: a > 0 ? figures[a] : undefined, to: b < last ? figures[b] : undefined })
            }}
          />
        )}
        <Field orientation="horizontal">
          <FieldLabel htmlFor={`${ids}-from`}>From</FieldLabel>
          <Input
            id={`${ids}-from`}
            inputMode="decimal"
            placeholder={figures.length ? rupees(figures[0]) : 'lowest'}
            value={boxText('from')}
            onChange={(e) => setTyped((x) => ({ ...x, from: e.target.value }))}
            onBlur={() => commitBox('from')}
            onKeyDown={onBoxKey('from')}
          />
          <FieldLabel htmlFor={`${ids}-to`}>To</FieldLabel>
          <Input
            id={`${ids}-to`}
            inputMode="decimal"
            placeholder={figures.length ? rupees(figures[last]) : 'highest'}
            value={boxText('to')}
            onChange={(e) => setTyped((x) => ({ ...x, to: e.target.value }))}
            onBlur={() => commitBox('to')}
            onKeyDown={onBoxKey('to')}
          />
        </Field>
      </Field>
      <RankLine caption={f.caption} rank={f.rank} onChange={f.setRank} />
      {rows > 0 && (
        <Field ref={more}>
          <FieldTitle>More conditions</FieldTitle>
          {Array.from({ length: rows }, (_, i) => (
            <Field key={i} data-cond-line orientation="horizontal" className="gap-1">
              {i === 1 && (
                <ToolbarChoice value={[parts.join]} onValueChange={(v) => v[0] && setParts({ ...parts, join: v[0] as NumberParts['join'] })} aria-label="Join the two conditions">
                  <ToolbarChoiceItem value="and">and</ToolbarChoiceItem>
                  <ToolbarChoiceItem value="or">or</ToolbarChoiceItem>
                </ToolbarChoice>
              )}
              <CondLine field={f.field} kind="number" caption={f.caption} cond={parts.extras[i]} onChange={(c) => setExtra(i, c)} />
              {parts.extras[i] && (
                <Button variant="ghost" size="icon-sm" aria-label={`Remove condition ${i + 1}`} title="Remove this condition" onClick={() => setExtra(i, null)}>
                  <XIcon />
                </Button>
              )}
            </Field>
          ))}
        </Field>
      )}
      {rows < 2 && (
        <Field orientation="horizontal">
          <Button variant="ghost" size="sm" onClick={addLine} disabled={rows > parts.extras.length}>
            <PlusIcon data-icon="inline-start" />
            Add a condition
          </Button>
        </Field>
      )}
    </FieldGroup>
  )
}
