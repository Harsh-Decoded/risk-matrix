// A column's value list in its header filter: every value the rows hold (no cap), each with how many rows hold it, a
// search that finds all the words typed in any order, Select all (or all shown while searching), ticks. Only the lines
// in view are drawn, so thirty thousand symbols open as fast as ten. The search box is the Tab stop; Down enters the
// list, Space or Enter ticks, Up from the first line goes back to the search.
import { useId, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import { Checkbox } from '@/components/ui/checkbox'
import { Field, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { Note } from '@/components/app/text'
import { cn } from '@/lib/utils'
import { offsetsOf, windowOf } from '../core/offsets'
import { entryKey, searchValues, type ValueEntry } from '../core/valueIndex'
import { VALUE_ALL, VALUE_BOX, VALUE_COUNT, VALUE_LINE, VALUE_LINE_ACTIVE } from './look'

const LINE = 26
const SHOWN = 10

export function ValueList({ entries, ticked, onChange, autoFocus = true }: { entries: readonly ValueEntry[]; ticked: ReadonlySet<string>; onChange: (next: ReadonlySet<string>) => void; autoFocus?: boolean }) {
  const id = useId()
  const listRef = useRef<HTMLDivElement>(null)
  const [search, setSearch] = useState('')
  const [top, setTop] = useState(0)
  const [active, setActive] = useState(-1)
  const shown = useMemo(() => searchValues(entries, search), [entries, search])
  const offsets = useMemo(() => offsetsOf(shown.map(() => LINE)), [shown])
  const win = windowOf(offsets, top, SHOWN * LINE)
  const allOn = shown.length > 0 && shown.every((e) => ticked.has(entryKey(e.value)))
  const toggle = (e: ValueEntry) => {
    const k = entryKey(e.value)
    const next = new Set(ticked)
    if (next.has(k)) next.delete(k)
    else next.add(k)
    onChange(next)
  }
  const allIdle = !shown.length || (!ticked.size && !search.trim())
  const toggleShown = () => {
    const next = new Set(ticked)
    for (const e of shown) {
      if (allOn) next.delete(entryKey(e.value))
      else next.add(entryKey(e.value))
    }
    onChange(next)
  }
  const onListKey = (e: KeyboardEvent<HTMLDivElement>) => {
    const move = (to: number) => {
      e.preventDefault()
      const i = Math.max(-1, Math.min(shown.length - 1, to))
      setActive(i)
      const el = e.currentTarget
      if (i >= 0 && i * LINE < el.scrollTop) el.scrollTop = i * LINE
      if (i >= 0 && (i + 1) * LINE > el.scrollTop + el.clientHeight) el.scrollTop = (i + 1) * LINE - el.clientHeight
      if (i < 0) document.getElementById(`${id}-search`)?.focus()
    }
    if (e.key === 'ArrowDown') move(active + 1)
    else if (e.key === 'ArrowUp') move(active - 1)
    else if (e.key === 'Home') move(0)
    else if (e.key === 'End') move(shown.length - 1)
    else if (e.key === 'PageDown') move(active + SHOWN)
    else if (e.key === 'PageUp') move(active - SHOWN)
    else if ((e.key === ' ' || e.key === 'Enter') && shown[active]) {
      e.preventDefault()
      toggle(shown[active]!)
    }
  }
  const lines = []
  for (let i = win.first; i <= win.last && i < shown.length; i++) {
    const e = shown[i]!
    const on = ticked.has(entryKey(e.value))
    lines.push(
      <div
        key={entryKey(e.value)}
        id={`${id}-v${i}`}
        role="option"
        aria-selected={on}
        // the list holds the focus (its active line is aria-activedescendant); a line takes it only from a click
        tabIndex={-1}
        className={cn(VALUE_LINE, i === active && VALUE_LINE_ACTIVE)}
        style={{ top: offsets.start(i), height: LINE }}
        onMouseDown={(ev) => ev.preventDefault()}
        onClick={() => {
          setActive(i)
          toggle(e)
        }}
        onKeyDown={(ev) => {
          if (ev.key !== ' ' && ev.key !== 'Enter') return
          ev.preventDefault()
          toggle(e)
        }}
      >
        <Checkbox checked={on} tabIndex={-1} aria-hidden />
        <span className="min-w-0 flex-1 truncate" title={e.label}>
          {e.label}
        </span>
        <span className={VALUE_COUNT}>{e.count.toLocaleString('en-IN')}</span>
      </div>,
    )
  }
  return (
    <div className="flex flex-col gap-1">
      <Input
        id={`${id}-search`}
        autoFocus={autoFocus}
        value={search}
        placeholder="Search values…"
        aria-label="Search values"
        onChange={(e) => {
          setSearch(e.target.value)
          setActive(-1)
          // the matches are drawn from the top: the list goes back there too, or it would show where it was scrolled
          setTop(0)
          if (listRef.current) listRef.current.scrollTop = 0
        }}
        onKeyDown={(e) => {
          if (e.key === 'ArrowDown' && shown.length) {
            e.preventDefault()
            setActive(0)
            document.getElementById(`${id}-list`)?.focus()
          }
          if (e.key === 'Enter' && search.trim()) {
            e.preventDefault()
            toggleShown()
          }
        }}
      />
      {/* ticking every value is no filter: with nothing ticked and no search, Select all has nothing to do */}
      <Field orientation="horizontal" className={VALUE_ALL} data-disabled={allIdle || undefined}>
        <Checkbox id={`${id}-all`} checked={allOn} onCheckedChange={toggleShown} disabled={allIdle} />
        <FieldLabel htmlFor={`${id}-all`}>
          {search.trim() ? `Select all shown (${shown.length.toLocaleString('en-IN')})` : `Select all (${entries.length.toLocaleString('en-IN')})`}
        </FieldLabel>
        <Note className="ml-auto">{ticked.size.toLocaleString('en-IN')} ticked</Note>
      </Field>
      <div
        ref={listRef}
        id={`${id}-list`}
        role="listbox"
        aria-multiselectable
        aria-label="Values"
        aria-activedescendant={active >= 0 ? `${id}-v${active}` : undefined}
        tabIndex={0}
        className={VALUE_BOX}
        style={{ height: Math.min(SHOWN, Math.max(1, shown.length)) * LINE + 2 }}
        onScroll={(e) => setTop(e.currentTarget.scrollTop)}
        onKeyDown={onListKey}
      >
        {shown.length === 0 ? (
          <Note className="px-2 py-1">No values match</Note>
        ) : (
          // clipped: the stock tick box's hit area reaches past the last line and would make a short list scroll
          <div className="relative overflow-clip" style={{ height: offsets.total }}>
            {lines}
          </div>
        )}
      </div>
    </div>
  )
}
