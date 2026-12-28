// A header line: the grid's own (the top table's captions) and every sub-table's, all with the same look. A click on a
// caption sorts (smallest first, largest first, none); the funnel filters; the menu button opens the column menu (its
// column lights in its own band while it is open); the right edge drags to resize and a double click fits the column to
// its caption, its totals and its widest line. Captions are words only, always whole on one line; the sort arrow follows.
//
// Keys: Up from the grid's first line enters the header on the cursor's column; Left / Right walk the captions, funnels
// and menu buttons; Enter sorts or opens; Down goes back to the rows.
//
// On a phone a caption is one button as big as its cell, opening a sheet with all of that (a tap, a finger held, its
// funnel); its right edge drags the width.
import { memo, useRef, useState, type CSSProperties, type KeyboardEvent, type MouseEvent } from 'react'
import { ChevronDownIcon } from 'lucide-react'
import { cn } from '@/lib/utils'
import { cellColumns } from '../core/columns'
import type { ColumnActions } from './columnActions'
import { ColumnMenu } from './ColumnMenu'
import { FilterButton, type ColumnFilter } from './FilterPopover'
import { cellPlace, laneColumns, laneTemplate, type LaneGeom } from './lane'
import { CAPTION, DROP_TARGET, HEAD_BUTTON, HEAD_CELL, HEAD_TOOL_LIT, MENU_BUTTON, PINNED, PIN_EDGE, RESIZE_EDGE, SORT_ARROW, SORT_GLYPH, FORMULA_MARK } from './look'
import { PhoneCaption } from './phone/PhoneCells'
import type { AnyCol, TableView } from './tableView'
import { useOnUse } from './useOnUse'

/** the header's keyboard stops, in order: caption, funnel, menu */
export const HEADER_KEY = 'data-hk'

/**
 * Where the keyboard goes after a change that may take a column's caption away (hidden, unpinned out of view, grouped
 * into a level): what a menu or sheet hands the focus back to goes with its column, and the focus would fall to the page.
 * Read before the change from the column's header cell; after it, gives the caption of `target` (none: the caption that
 * took this column's place, the next one, else the one before), then this column's own caption, then that neighbour, else
 * the grid.
 */
export function captionAfter(cell: HTMLElement | null, table: number, own: string, target?: string): () => HTMLElement | null {
  const grid = cell?.closest<HTMLElement>('[role=treegrid]') ?? null
  const row = cell?.closest('[role=row]')
  if (!cell || !row) return () => grid
  const cells = [...row.querySelectorAll<HTMLElement>('[data-hc]')]
  const at = cells.indexOf(cell)
  const near = (cells[at + 1] ?? cells[at - 1])?.dataset.hc
  const wanted = [target === undefined ? near : `${table}:${target}`, `${table}:${own}`, near]
  // a header row taken away (a level made, bands closed) still answers with its old captions: only those on the page count
  const cap = (hc: string | undefined) => (hc ? row.querySelector<HTMLElement>(`[data-hc="${hc}"] [${HEADER_KEY}="cap"]`) : null)
  return () => (row.isConnected ? wanted.map(cap).find((x) => x?.isConnected) : undefined) ?? grid
}

/** A column menu's change: the caption found takes the focus once it is drawn, brought out from under the pinned captions. */
function keepHeaderFocus(cell: HTMLElement | null, table: number, own: string, target: string | undefined, reveal?: (stop: HTMLElement) => void) {
  const after = captionAfter(cell, table, own, target)
  setTimeout(() => {
    const stop = after()
    stop?.focus()
    if (!stop?.hasAttribute(HEADER_KEY)) return
    stop.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    reveal?.(stop)
  })
}

/**
 * Left / Right / Home / End between a header's keyboard stops; Down leaves the header. `onReveal` gets the stop moved to:
 * the browser counts a caption under the pinned captions (or a band's indent) as shown, the lane brings it out.
 */
export function headerKeys(e: KeyboardEvent<HTMLDivElement>, onLeave?: () => void, onReveal?: (stop: HTMLElement) => void) {
  const stops = [...e.currentTarget.querySelectorAll<HTMLElement>(`[${HEADER_KEY}]`)]
  const i = stops.indexOf(e.target as HTMLElement)
  if (i < 0) return
  const go = (j: number) => {
    const el = stops[Math.max(0, Math.min(stops.length - 1, j))]
    if (!el) return
    e.preventDefault()
    el.focus()
    el.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    onReveal?.(el)
  }
  if (e.key === 'ArrowRight') go(i + 1)
  else if (e.key === 'ArrowLeft') go(i - 1)
  else if (e.key === 'Home') go(0)
  else if (e.key === 'End') go(stops.length - 1)
  else if (e.key === 'ArrowDown' && !e.altKey && onLeave) {
    e.preventDefault()
    onLeave()
  }
}

type HeaderLaneProps<T> = {
  table: TableView<T>
  lane: LaneGeom
  height: number
  actions: ColumnActions
  filterFor?: (table: number, col: string) => ColumnFilter | null
  /** the band the header heads ('' = the grid's own header): its lane carries it, so a lit column stays in its band */
  band: string
  className?: string
  /** Down from the header: back to the rows */
  onLeave?: () => void
  /** a caption the keys walked to: its column (of table `table`, in a lane `indent` px in) comes into view whole */
  onReveal?: (table: number, col: string, indent: number) => void
  phone?: boolean
}

/** A column's name with the columns drawn in its cells: "Client and Client name". */
const fullCaption = (c: AnyCol) => cellColumns(c).map((x) => x.caption).join(' and ')

/** A header redraws only when its table, place or handlers change (a live tick changes none of them). */
function sameHeader<T>(a: HeaderLaneProps<T>, b: HeaderLaneProps<T>): boolean {
  for (const k of Object.keys(b) as (keyof HeaderLaneProps<T>)[]) {
    if (k === 'lane') continue
    if (a[k] !== b[k]) return false
  }
  return a.lane.indent === b.lane.indent && a.lane.stick === b.lane.stick && a.lane.from === b.lane.from && a.lane.to === b.lane.to
}

export const HeaderLane = memo(HeaderLaneInner, sameHeader) as typeof HeaderLaneInner

function HeaderLaneInner<T>(p: HeaderLaneProps<T>) {
  const { table, lane, height, actions, onReveal } = p
  const cols = laneColumns(table, lane.from, lane.to)
  const lastPinned = table.spans.pinned - 1
  const hidden = table.all.filter((c) => !c.visible && !c.locked)
  // a stop's cell names its column (`table:column`)
  const reveal =
    onReveal &&
    ((stop: HTMLElement) => {
      const id = stop.closest<HTMLElement>('[data-hc]')?.dataset.hc
      const own = `${table.index}:`
      if (id?.startsWith(own)) onReveal(table.index, id.slice(own.length), lane.indent)
    })
  return (
    // the arrows between the header's stops are its own (the grid's keys are for the rows)
    // oxlint-disable-next-line jsx-a11y/no-static-element-interactions
    <div
      data-t={table.index}
      data-b={p.band}
      className={cn('grid shrink-0', p.className)}
      style={{ position: 'sticky', left: lane.stick, width: table.spans.width, height, gridTemplateColumns: laneTemplate(table, lane.from, lane.to) }}
      onKeyDown={(e) => headerKeys(e, p.onLeave, reveal)}
    >
      {cols.map(([c, i], n) => {
        // a phone's caption answers for every column in its cells: there is no other way to theirs
        const own = p.phone ? cellColumns(c) : [c]
        const cell = {
          col: c,
          index: i,
          table: table.index,
          sort: table.sort && own.some((x) => x.id === table.sort?.id) ? (table.sort.desc ? ('desc' as const) : ('asc' as const)) : undefined,
          className: cn(HEAD_CELL, i < table.spans.pinned && PINNED, i === lastPinned && PIN_EDGE),
          style: cellPlace(table, lane, i, n),
        }
        if (p.phone)
          return (
            <PhoneCaption
              key={c.id}
              {...cell}
              caption={c.caption}
              name={fullCaption(c)}
              filters={own.some((x) => !!p.filterFor?.(table.index, x.id))}
              filtered={own.some((x) => p.filterFor?.(table.index, x.id)?.active)}
              onOpen={own.some((x) => !x.locked) ? () => actions.open(table.index, c.id) : undefined}
              onResize={c.locked ? undefined : (w, done) => actions.resize(table.index, c.id, w, done)}
            />
          )
        return <HeaderCell key={c.id} {...cell} band={p.band} hidden={hidden} actions={actions} filter={p.filterFor?.(table.index, c.id) ?? null} reveal={reveal} />
      })}
    </div>
  )
}

const DRAG_TYPE = 'application/x-grid-column'

/**
 * A right-click on a caption opens its column menu. A window the caption opened (its filter) is
 * drawn elsewhere, yet its events still come up through the cell: a right-click in it keeps the browser's own menu, so
 * Paste works in its boxes, and goes no further (the rows' menu around a sub-table's header would take it).
 */
export function captionRightClick(e: MouseEvent<HTMLElement>, arranged: boolean, openMenu: () => void) {
  if (!e.currentTarget.contains(e.target as Node)) {
    e.stopPropagation()
    return
  }
  if (!arranged) return
  e.preventDefault()
  e.stopPropagation()
  openMenu()
}

function HeaderCell(p: {
  col: AnyCol
  /** brings a caption the keys moved to out from under the pinned captions */
  reveal?: (stop: HTMLElement) => void
  index: number
  table: number
  band: string
  sort: 'asc' | 'desc' | undefined
  className: string
  style: CSSProperties | undefined
  hidden: readonly AnyCol[]
  actions: ColumnActions
  filter: ColumnFilter | null
}) {
  const { col, table, actions, filter } = p
  const [over, setOver] = useState(false)
  const drag = useRef<{ x: number; w: number } | null>(null)
  const cell = useRef<HTMLDivElement>(null)
  const menu = useOnUse('menu', (open) => actions.lit(table, open ? col.id : null, p.band))
  const name = fullCaption(col)
  const arranged = !col.locked
  const nextSort = p.sort === undefined ? false : p.sort === 'asc' ? true : null
  const menuButton = (
    <button
      type="button"
      tabIndex={-1}
      data-hk="menu"
      aria-label={`${col.caption} menu`}
      className={cn(MENU_BUTTON, menu.open && HEAD_TOOL_LIT)}
      {...(menu.used ? undefined : menu.button)}
    >
      <ChevronDownIcon className="size-3.5" />
    </button>
  )
  return (
    <div
      role="columnheader"
      // the caption, funnel and menu inside are the header's stops; the cell itself takes the focus only from a click
      tabIndex={-1}
      aria-colindex={p.index + 1}
      aria-sort={p.sort === 'asc' ? 'ascending' : p.sort === 'desc' ? 'descending' : undefined}
      ref={cell}
      data-hc={`${table}:${col.id}`}
      className={cn(p.className, filter ? 'pr-9' : 'pr-5', over && DROP_TARGET)}
      style={p.style}
      onContextMenu={(e) => captionRightClick(e, arranged, () => menu.set(true))}
      onDragOver={(e) => {
        if (!arranged || !e.dataTransfer.types.includes(DRAG_TYPE)) return
        e.preventDefault()
        setOver(true)
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        setOver(false)
        const from = e.dataTransfer.getData(DRAG_TYPE)
        const [t, id] = from.split('\u0001')
        if (id && Number(t) === table && id !== col.id) actions.move(table, id, col.id)
      }}
    >
      <button
        type="button"
        tabIndex={-1}
        data-hk="cap"
        draggable={arranged}
        className={cn(HEAD_BUTTON, col.figure && 'justify-end')}
        title={`${name}${col.source.hint ? `. ${col.source.hint}` : ''}${arranged ? '. Click to sort, drag to move' : ''}`}
        onDragStart={(e) => {
          e.dataTransfer.setData(DRAG_TYPE, `${table}\u0001${col.id}`)
          e.dataTransfer.effectAllowed = 'move'
        }}
        onClick={() => arranged && actions.sort(table, col.id, nextSort)}
        onKeyDown={(e) => {
          // the menu from the keyboard: Alt Down, Shift F10 or the menu key
          if ((e.altKey && e.key === 'ArrowDown') || (e.shiftKey && e.key === 'F10') || e.key === 'ContextMenu') {
            e.preventDefault()
            e.stopPropagation()
            menu.set(true)
          }
        }}
      >
        {col.formula && <span className={cn('shrink-0', FORMULA_MARK)}>fx</span>}
        <span className={CAPTION}>{col.caption}</span>
        {p.sort && <span className={SORT_ARROW}>{SORT_GLYPH[p.sort]}</span>}
      </button>
      {filter && <FilterButton f={filter} className="absolute top-0 right-5" stop />}
      {arranged &&
        (menu.used ? (
          <ColumnMenu trigger={menuButton} open={menu.open} onOpenChange={menu.set} col={col} name={name} table={table} sorted={!!p.sort} hidden={p.hidden} actions={actions} keepFocus={(target) => keepHeaderFocus(cell.current, table, col.id, target, p.reveal)} />
        ) : (
          menuButton
        ))}
      {/* the edge drags the width; a double click fits it. Mouse only: Fit width in the menu is the keyboard's way */}
      {/* oxlint-disable-next-line jsx-a11y/no-static-element-interactions */}
      <div
        aria-hidden
        className={RESIZE_EDGE}
        onPointerDown={(e) => {
          e.preventDefault()
          e.stopPropagation()
          drag.current = { x: e.clientX, w: col.width }
          e.currentTarget.setPointerCapture(e.pointerId)
        }}
        onPointerMove={(e) => {
          const d = drag.current
          if (d) actions.resize(table, col.id, d.w + e.clientX - d.x, false)
        }}
        onPointerUp={(e) => {
          const d = drag.current
          drag.current = null
          if (d) actions.resize(table, col.id, d.w + e.clientX - d.x, true)
        }}
        onDoubleClick={() => actions.fit(table, col.id)}
      />
    </div>
  )
}
