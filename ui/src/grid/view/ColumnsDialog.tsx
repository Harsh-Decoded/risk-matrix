// The Columns dialog: the shown columns on the left in their order, the hidden ones on the right, arrow buttons
// between, a search box over each list. Keyboard: each list is one Tab stop, Up / Down walk it, typing goes to that
// side's search box (Down there returns to the list); on the shown list Space picks the column up, Up / Down carry it,
// Space or Enter puts it down, Esc puts it back; Right hides the column, Left (on the hidden list) shows it; Tab from a
// shown column reaches its join and pin buttons. Mouse: drag a column by its name, within the shown list to reorder or
// across the lists to show or hide it. Nothing reaches the grid until Apply; Cancel, Esc or a click outside drop the
// changes.
import { useEffect, useRef, useState, type DragEvent, type KeyboardEvent } from 'react'
import { ChevronLeftIcon, ChevronRightIcon, Link2Icon, PinIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { Keys } from '@/components/app/text'
import { cn } from '@/lib/utils'
import { COLUMN_ITEM, COLUMN_ITEM_DRAGGED, COLUMN_ITEM_PICKED, COLUMN_LIST, FORMULA_MARK, toggleIcon } from './look'
import {
  draftOf,
  draftSignature,
  dropOnto,
  hiddenOf,
  matchesSearch,
  moveNextTo,
  sameDraft,
  setFixed,
  setJoin,
  setVisible,
  showAll,
  shownOf,
  type Arranged,
  type ColumnDraft,
} from '../core/columnDraft'

type Side = 'shown' | 'hidden'
const NO_SEARCH: Record<Side, string> = { shown: '', hidden: '' }

/** a key that types a character (no Ctrl / Alt / Meta), which the list hands to its search box */
const typesText = (e: KeyboardEvent) => e.key.length === 1 && e.key !== ' ' && !e.ctrlKey && !e.altKey && !e.metaKey

export function ColumnsDialog({
  title = 'Columns',
  open,
  onOpenChange,
  finalFocus,
  columns,
  onApply,
}: {
  /** the dialog's title, where a grid has several tables */
  title?: string
  open: boolean
  onOpenChange: (open: boolean) => void
  finalFocus?: () => HTMLElement | boolean
  /** every column the user may arrange, in layout order (hidden ones included) */
  columns: readonly Arranged[]
  /** Apply: the columns as they were when the dialog opened, and as they are now */
  onApply: (base: ColumnDraft, draft: ColumnDraft) => void
}) {
  const [base, setBase] = useState<ColumnDraft>(() => draftOf(columns))
  const [draft, setDraft] = useState<ColumnDraft>(base)
  const [search, setSearch] = useState(NO_SEARCH)
  const [focus, setFocus] = useState<Record<Side, string | null>>({ shown: null, hidden: null })
  const [picked, setPicked] = useState<{ id: string; before: ColumnDraft } | null>(null)
  const [dragging, setDragging] = useState<{ id: string; from: Side } | null>(null)
  // each opening starts from the grid's columns as they are (a dismissed draft is gone); while open, columns that
  // change under an untouched draft (the scenario shocks arriving, a schema refresh) replace it
  const signature = draftSignature(draftOf(columns))
  const [seen, setSeen] = useState<string | null>(open ? signature : null)
  if (!open && seen !== null) setSeen(null)
  if (open && seen !== signature) {
    setSeen(signature)
    const opening = seen === null
    if (opening || sameDraft(base, draft)) {
      const d = draftOf(columns)
      setBase(d)
      setDraft(d)
      setPicked(null)
      setDragging(null)
    }
    if (opening) {
      setSearch(NO_SEARCH)
      setFocus({ shown: null, hidden: null })
    }
  }
  const lists = useRef<Record<Side, HTMLDivElement | null>>({ shown: null, hidden: null })
  const boxes = useRef<Record<Side, HTMLInputElement | null>>({ shown: null, hidden: null })
  const listOf = (side: Side) => (side === 'shown' ? shownOf(draft) : hiddenOf(draft)).filter((c) => matchesSearch(c.caption, search[side]))
  const shown = listOf('shown')
  const hidden = listOf('hidden')
  const current = (side: Side) => {
    const list = side === 'shown' ? shown : hidden
    return list.find((c) => c.id === focus[side]) ?? list[0]
  }
  const itemEl = (side: Side, id: string) => lists.current[side]?.querySelector<HTMLElement>(`[data-col="${CSS.escape(id)}"]`)
  // a column that moves to the other list is focused after that render (an animation frame never comes in a hidden tab)
  const focusNext = useRef<{ side: Side; id: string } | null>(null)
  useEffect(() => {
    const f = focusNext.current
    if (!f) return
    focusNext.current = null
    lists.current[f.side]?.querySelector<HTMLElement>(`[data-col="${CSS.escape(f.id)}"]`)?.focus()
  })
  /** focus to a column: at once when it is in the list already (the next key goes to it), else once it is drawn */
  const focusItem = (side: Side, id: string | undefined) => {
    if (!id) return
    setFocus((f) => ({ ...f, [side]: id }))
    const el = itemEl(side, id)
    if (el) el.focus()
    else focusNext.current = { side, id }
  }
  /** hides or shows a column; the focus stays in its list on the next column */
  const flip = (side: Side, id: string) => {
    const list = side === 'shown' ? shown : hidden
    const i = list.findIndex((c) => c.id === id)
    const next = list[i + 1] ?? list[i - 1]
    const other: Side = side === 'shown' ? 'hidden' : 'shown'
    setDraft((d) => setVisible(d, id, side === 'hidden'))
    setPicked(null)
    focusItem(side, next?.id)
    if (next) return
    // the column is focused in the other list, so that list's search must not hide it
    const caption = list[i]?.caption ?? ''
    if (!matchesSearch(caption, search[other])) setSearch((s) => ({ ...s, [other]: '' }))
    focusItem(other, id)
  }
  const typeInto = (side: Side, text: string) => {
    setSearch((s) => ({ ...s, [side]: s[side] + text }))
    boxes.current[side]?.focus()
  }
  const onKey = (side: Side, e: KeyboardEvent<HTMLDivElement>, id: string) => {
    if (e.target !== e.currentTarget) return
    const list = side === 'shown' ? shown : hidden
    const i = list.findIndex((c) => c.id === id)
    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0
    if (step) {
      e.preventDefault()
      const to = list[i + step]
      if (!to) return
      // fixed columns are drawn first, so a picked column moves only among those with its own fixed state
      if (picked?.id === id && to.fixed !== list[i]?.fixed) return
      if (picked?.id === id) setDraft((d) => moveNextTo(d, id, to.id, step > 0))
      focusItem(side, picked?.id === id ? id : to.id)
    } else if (e.key === 'Home' || e.key === 'End') {
      e.preventDefault()
      focusItem(side, (e.key === 'Home' ? list[0] : list.at(-1))?.id)
    } else if (side === 'shown' && (e.key === ' ' || (e.key === 'Enter' && picked))) {
      e.preventDefault()
      setPicked(picked?.id === id ? null : { id, before: draft })
    } else if (e.key === 'Escape' && picked) {
      // puts the picked column back; the key stops here, so the dialog stays open
      e.preventDefault()
      e.stopPropagation()
      setDraft(picked.before)
      setPicked(null)
    } else if ((side === 'shown' && e.key === 'ArrowRight') || (side === 'hidden' && e.key === 'ArrowLeft')) {
      e.preventDefault()
      flip(side, id)
    } else if (typesText(e) && !picked) {
      e.preventDefault()
      typeInto(side, e.key)
    }
  }
  const onSearchKey = (side: Side, e: KeyboardEvent<HTMLInputElement>) => {
    const list = side === 'shown' ? shown : hidden
    if (e.key === 'ArrowDown' || e.key === 'Enter') {
      e.preventDefault()
      focusItem(side, (current(side) ?? list[0])?.id)
    } else if (e.key === 'Escape' && search[side]) {
      // the first Esc clears the search, the next one closes the dialog
      e.preventDefault()
      e.stopPropagation()
      setSearch((s) => ({ ...s, [side]: '' }))
    }
  }
  const dropOn = (side: Side, target: string | null, e: DragEvent) => {
    e.preventDefault()
    const d = dragging
    setDragging(null)
    if (!d) return
    setDraft((x) => dropOnto(x, d.id, target, side === 'shown'))
  }
  const pane = (side: Side) => {
    const list = side === 'shown' ? shown : hidden
    const all = side === 'shown' ? shownOf(draft) : hiddenOf(draft)
    const tabStop = current(side)?.id
    const title = side === 'shown' ? 'Shown' : 'Hidden'
    return (
      <Card size="sm" className="min-w-0 flex-1">
        <CardHeader>
          <CardTitle id={`cols-${side}`}>
            {title} ({search[side] ? `${list.length} of ${all.length}` : all.length})
          </CardTitle>
        </CardHeader>
        <CardContent className="flex flex-col gap-2">
          <Input
            ref={(el) => {
              boxes.current[side] = el
            }}
            type="search"
            aria-label={`Search the ${title.toLowerCase()} columns`}
            placeholder="Search"
            autoComplete="off"
            value={search[side]}
            onChange={(e) => setSearch((s) => ({ ...s, [side]: e.target.value }))}
            onKeyDown={(e) => onSearchKey(side, e)}
          />
          {/* the list is the mouse's drop target for the end of the list; by keyboard the items move themselves */}
          <div
            ref={(el) => {
              lists.current[side] = el
            }}
            role="listbox"
            tabIndex={-1}
            aria-labelledby={`cols-${side}`}
            className={COLUMN_LIST}
            onDragOver={(e) => dragging && e.preventDefault()}
            onDrop={(e) => dropOn(side, null, e)}
          >
            {list.map((c) => {
              const isPicked = picked?.id === c.id
              const isStop = c.id === tabStop
              const first = shownOf(draft)[0]?.id === c.id
              return (
                <div
                  key={c.id}
                  role="option"
                  aria-selected={isStop}
                  data-col={c.id}
                  tabIndex={isStop ? 0 : -1}
                  aria-keyshortcuts={side === 'shown' ? 'Space ArrowRight' : 'ArrowLeft'}
                  draggable
                  className={cn(COLUMN_ITEM, isPicked && COLUMN_ITEM_PICKED, dragging?.id === c.id && COLUMN_ITEM_DRAGGED)}
                  aria-label={isPicked ? `${c.caption}, picked up: Up and Down move it, Space puts it down, Esc puts it back` : c.caption}
                  onFocus={() => setFocus((f) => (f[side] === c.id ? f : { ...f, [side]: c.id }))}
                  onKeyDown={(e) => onKey(side, e, c.id)}
                  onDragStart={(e) => {
                    e.dataTransfer.effectAllowed = 'move'
                    e.dataTransfer.setData('text/plain', c.id)
                    setDragging({ id: c.id, from: side })
                  }}
                  onDragOver={(e) => dragging && e.preventDefault()}
                  onDrop={(e) => {
                    e.stopPropagation()
                    dropOn(side, c.id, e)
                  }}
                  onDragEnd={() => setDragging(null)}
                >
                  <span className="min-w-0 flex-1 truncate">
                    {c.caption}
                    {c.formula && <span className={cn('ml-1', FORMULA_MARK)}>fx</span>}
                  </span>
                  {/* the current column's buttons are Tab stops */}
                  {side === 'shown' && !first && (
                    <Button
                      variant="ghost"
                      size="icon-xs"
                      tabIndex={isStop ? 0 : -1}
                      onClick={() => setDraft((d) => setJoin(d, c.id, !c.join))}
                      aria-label={`${c.join ? 'Separate' : 'Join'} ${c.caption} ${c.join ? 'from' : 'with'} the column above`}
                      title={c.join ? 'Shown in the cell of the column above: click to separate' : 'Show in the cell of the column above'}
                      aria-pressed={c.join}
                    >
                      <Link2Icon className={toggleIcon(c.join)} />
                    </Button>
                  )}
                  {side === 'shown' && (
                    <Button
                      variant="ghost"
                      size="icon-xs"
                      tabIndex={isStop ? 0 : -1}
                      onClick={() => setDraft((d) => setFixed(d, c.id, !c.fixed))}
                      aria-label={`${c.fixed ? 'Unfix' : 'Fix'} ${c.caption}`}
                      aria-pressed={c.fixed}
                      title={c.fixed ? 'Fixed at the left: click to unfix' : 'Fix at the left'}
                    >
                      <PinIcon className={toggleIcon(c.fixed)} />
                    </Button>
                  )}
                </div>
              )
            })}
          </div>
        </CardContent>
      </Card>
    )
  }
  const shownCur = current('shown')
  const hiddenCur = current('hidden')
  const changed = !sameDraft(base, draft)
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogFrame className="sm:max-w-2xl" finalFocus={finalFocus}>
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>
            Drag a column by its name to reorder, show or hide it. By keyboard: type to search, <Keys keys="Space" /> picks a column, <Keys keys="Up" /> and{' '}
            <Keys keys="Down" /> move it, <Keys keys="Space" /> puts it down; <Keys keys="Right" /> hides, <Keys keys="Left" /> shows; <Keys keys="Tab" /> reaches the
            column&apos;s join and pin buttons. Changes reach the grid on Apply.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <div className="flex items-stretch gap-2">
            {pane('shown')}
            <div className="flex flex-col justify-center gap-1">
              <Button variant="outline" size="icon-sm" disabled={!shownCur} onClick={() => shownCur && flip('shown', shownCur.id)} aria-label={shownCur ? `Hide ${shownCur.caption}` : 'Hide'} title="Hide the column picked on the left">
                <ChevronRightIcon />
              </Button>
              <Button variant="outline" size="icon-sm" disabled={!hiddenCur} onClick={() => hiddenCur && flip('hidden', hiddenCur.id)} aria-label={hiddenCur ? `Show ${hiddenCur.caption}` : 'Show'} title="Show the column picked on the right">
                <ChevronLeftIcon />
              </Button>
            </div>
            {pane('hidden')}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="outline" disabled={hiddenOf(draft).length === 0} onClick={() => setDraft(showAll)}>
            Show all
          </Button>
          <DialogClose render={<Button variant="outline" />}>Cancel</DialogClose>
          <Button
            disabled={!changed}
            onClick={() => {
              onApply(base, draft)
              onOpenChange(false)
            }}
          >
            Apply
          </Button>
        </DialogFooter>
      </DialogFrame>
    </Dialog>
  )
}
