// The parts of the grid a finger uses, in place of the wide grid's small buttons: the cell that names a line (a tap opens
// the line), a caption (a tap, a finger held or its funnel opens the column's sheet; its right edge drags the width), and
// the name of the sub-table being read (its arrow closes it).
import { useEffect, useRef, type CSSProperties } from 'react'
import { ChevronUpIcon, FunnelIcon, PlayIcon } from 'lucide-react'
import type { RowMark } from '../../core/rowMark'
import { cn } from '@/lib/utils'
import { CAPTION_TEXT, MARK_BANG, SORT_ARROW, SORT_GLYPH, TRIANGLE, TRIANGLE_OPEN, FORMULA_MARK, MARK_TEXT } from '../look'
import type { AnyCol } from '../tableView'
import { NAME_BUTTON, NAME_LINES, NAME_MORE, PHONE_CAPTION, STUCK_BEFORE, STUCK_CLOSE, STUCK_MORE, STUCK_NAME, STUCK_STEP, STUCK_TITLE, PHONE_FUNNEL, PHONE_FUNNEL_IDLE, PHONE_FUNNEL_ON, PHONE_RESIZE_EDGE, WRAPPED } from './look'
import type { NamePart } from './pinned'

/** A line's name: alone on two lines, or with what else it is called under it, cut where the column ends. */
export function PhoneName({
  parts,
  canOpen,
  open,
  mark,
  onTap,
}: {
  parts: readonly NamePart[]
  /** the line opens a table under it (else a tap shows every column of it) */
  canOpen: boolean
  open: boolean
  mark: RowMark | undefined
  onTap: () => void
}) {
  const [first, ...more] = parts
  const label = parts.map((p) => p.text).join(', ')
  return (
    <button type="button" tabIndex={-1} className={NAME_BUTTON} aria-label={canOpen ? `${label}, ${open ? 'close' : 'open'}` : `${label}, every column`} onClick={onTap}>
      {canOpen && <PlayIcon className={cn(TRIANGLE, open && TRIANGLE_OPEN)} />}
      {mark && (
        <span className={cn(MARK_BANG, MARK_TEXT[mark.tone])}>
          !<span className="sr-only">{mark.reason}</span>
        </span>
      )}
      {more.length ? (
        <span className={NAME_LINES}>
          <span className="block truncate">{first?.content}</span>
          <span className={NAME_MORE}>
            {more.map((p, k) => (
              <span key={k}>
                {k > 0 && ' · '}
                {p.content}
              </span>
            ))}
          </span>
        </span>
      ) : (
        <span className={cn(WRAPPED, 'min-w-0')}>{first?.content}</span>
      )}
    </button>
  )
}

/** how long a finger is held on a caption before its sheet opens (a browser with no long-press menu: iOS) */
const HOLD_MS = 500

/** A column's caption: the whole cell is one button; a column that filters shows its funnel; the right edge resizes. */
export function PhoneCaption({
  col,
  caption,
  name,
  table,
  index,
  sort,
  filters,
  filtered,
  className,
  style,
  onOpen,
  onResize,
}: {
  col: AnyCol
  caption: string
  /** the column's name, with every column drawn in its cells */
  name: string
  table: number
  index: number
  sort: 'asc' | 'desc' | undefined
  /** a column in the cell filters: its funnel shows */
  filters: boolean
  filtered: boolean
  className: string
  style: CSSProperties | undefined
  /** none: nothing in it the user arranges (a locked column) */
  onOpen?: () => void
  /** a width dragged by the edge; `done` once the finger is lifted */
  onResize?: (width: number, done: boolean) => void
}) {
  const drag = useRef<{ x: number; w: number } | null>(null)
  const hold = useRef<ReturnType<typeof setTimeout> | null>(null)
  // the sheet a held finger opened: the long-press menu and the click as the finger lifts do not open it again
  const held = useRef(false)
  const letGo = () => {
    if (hold.current) clearTimeout(hold.current)
    hold.current = null
  }
  useEffect(() => () => clearTimeout(hold.current ?? undefined), [])
  return (
    <div
      role="columnheader"
      tabIndex={-1}
      aria-colindex={index + 1}
      aria-sort={sort === 'asc' ? 'ascending' : sort === 'desc' ? 'descending' : undefined}
      data-hc={`${table}:${col.id}`}
      className={cn(className, filters ? 'pr-7' : 'pr-3.5')}
      style={style}
      // a finger held (or a right-click) opens the column's sheet, as a tap does
      onContextMenu={(e) => {
        if (!onOpen) return
        e.preventDefault()
        letGo()
        if (!held.current) onOpen()
      }}
    >
      <button
        type="button"
        tabIndex={-1}
        data-hk="cap"
        aria-haspopup={onOpen && 'dialog'}
        aria-label={onOpen ? `${name}${filtered ? ', filtered' : ''}: sort, filter and more` : name}
        disabled={!onOpen}
        className={cn(PHONE_CAPTION, col.figure && 'justify-end text-right')}
        onClick={() => {
          if (held.current) held.current = false
          else onOpen?.()
        }}
        onPointerDown={(e) => {
          held.current = false
          if (e.pointerType !== 'touch' || !onOpen) return
          letGo()
          hold.current = setTimeout(() => {
            hold.current = null
            held.current = true
            onOpen()
          }, HOLD_MS)
        }}
        onPointerUp={letGo}
        onPointerCancel={letGo}
        onPointerLeave={letGo}
      >
        {col.formula && <span className={cn('shrink-0', FORMULA_MARK)}>fx</span>}
        <span className={cn(CAPTION_TEXT, WRAPPED, 'min-w-0')}>{caption}</span>
        {sort && <span className={SORT_ARROW}>{SORT_GLYPH[sort]}</span>}
      </button>
      {filters && (
        <button type="button" tabIndex={-1} aria-label={`Filter ${name}${filtered ? ', filtered' : ''}`} disabled={!onOpen} className={cn(PHONE_FUNNEL, filtered ? PHONE_FUNNEL_ON : PHONE_FUNNEL_IDLE)} onClick={onOpen}>
          <FunnelIcon className="size-3" />
        </button>
      )}
      {onResize && (
        // the edge drags the width: a finger's target only (the keyboard has Fit width in the wide grid's column menu)
        // oxlint-disable-next-line jsx-a11y/no-static-element-interactions
        <div
          aria-hidden
          className={PHONE_RESIZE_EDGE}
          onPointerDown={(e) => {
            e.preventDefault()
            e.stopPropagation()
            drag.current = { x: e.clientX, w: col.width }
            e.currentTarget.setPointerCapture(e.pointerId)
          }}
          onPointerMove={(e) => {
            const d = drag.current
            if (d) onResize(d.w + e.clientX - d.x, false)
          }}
          onPointerUp={(e) => {
            const d = drag.current
            drag.current = null
            if (d) onResize(d.w + e.clientX - d.x, true)
          }}
          onPointerCancel={() => {
            const d = drag.current
            drag.current = null
            if (d) onResize(d.w, true)
          }}
        />
      )}
    </div>
  )
}

/** The sub-table being read, once the row that opened it has scrolled away: the groups above it, then its own names. */
export function StuckTitle({ before, names, width, height, onClose }: { before: readonly string[]; names: readonly string[]; width: number; height: number; onClose: () => void }) {
  const [name, ...more] = names
  return (
    <div className={STUCK_TITLE} style={{ width, height }}>
      {before.length > 0 && (
        <>
          <span className={STUCK_BEFORE}>{before.join(' › ')}</span>
          <span className={STUCK_STEP}> › </span>
        </>
      )}
      <span className={STUCK_NAME}>{name}</span>
      {more.length > 0 && <span className={STUCK_MORE}>{more.join(', ')}</span>}
      <button type="button" tabIndex={-1} className={STUCK_CLOSE} aria-label={`Close ${names.join(', ')}`} onClick={onClose}>
        <ChevronUpIcon className="size-4" />
      </button>
    </div>
  )
}
