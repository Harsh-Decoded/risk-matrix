// The scroller: one scroll area for every table in view (the top table and every open band), with the header stuck at
// the top and the totals at the bottom. The lines are drawn on a screen of their own (Screen), so no scroll is fast
// enough to show a blank band. Every line's height is known in advance (no measuring), so nothing moves after it appears.
//
// The grid itself is the one Tab stop; the arrows move a cursor (a line's key and a column), the crosshair shows it
// while the grid has the focus: itself, a caption, or a menu one of them opened. There is no outline around the whole
// table: the cursor cell's ring is the focus mark.
//
// On a phone (`phone`) it is the same scroller with the same lines, used by finger: a tap on a line's name opens its
// table (or a row's every column), a held finger shows any line's every column, a tap on a caption opens the column's
// sheet. The sub-table being read takes the place of the grid's own captions at the top, so two lines stay there, not
// three.
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type ReactNode } from 'react'
import type { Value } from '@/grid/core/expr'
import type { RowMark } from '../core/rowMark'
import type { RowAction } from '@/grid/types'
import { ContextMenu, ContextMenuContent, ContextMenuTrigger } from '@/components/ui/context-menu'
import { useLatest } from '@/hooks/use-latest'
import { cn } from '@/lib/utils'
import { bandId, type BandItem } from '../core/bands'
import { laneScroll, revealInLane, visibleColumns } from '../core/columnSpans'
import { pathWords } from '../core/levels'
import type { Node } from '../core/modes'
import type { Move } from '../core/navigate'
import { offsetsOf } from '../core/offsets'
import { bandLineHeight, lineHeights, type LineSizes } from '../core/sizes'
import { stuckBand } from '../core/stuckBand'
import type { ColumnActions } from './columnActions'
import { FooterLane, type FootLine } from './FooterLane'
import { HeaderLane } from './HeaderLane'
import type { ColumnFilter } from './FilterPopover'
import { Line, type TitleAction } from './Line'
import { LineMenu, type ExportUnder } from './LineMenu'
import { TotalsMenuItems } from './TotalsMenu'
import { HEAD_ROW, lineRow, type LaneGeom } from './lane'
import { LEFT_STEP, Screen, useScreen } from './Screen'
import { BOX_GAP, COLUMN_MARGIN, INDENT, SCROLLER, STUCK_BAND } from './look'
import { PHONE_INDENT, PHONE_SCROLLER } from './phone/look'
import { StuckTitle } from './phone/PhoneCells'
import type { PhoneUse } from './phone/phoneUse'
import type { AnyCol, Ranges, TableView } from './tableView'

export type SurfaceProps<T> = {
  gid: string
  label: string
  /** sub-tables drawn as framed boxes */
  boxed?: boolean
  items: readonly BandItem<Node<T>>[]
  index: ReadonlyMap<string, number>
  tables: readonly TableView<T>[]
  /** each table's span of barred or scaled columns (by table index) */
  ranges: readonly (Ranges | undefined)[]
  /** the table whose captions head the scroller */
  headTable: number
  /** the lines' heights (the same object while the text and row sizes stay) */
  sizes: LineSizes
  /** lines stuck under the rows: the totals, then the page's own lines */
  foot: readonly FootLine[]
  /** a band's totals line, by the index of the line */
  footOf: (index: number) => Record<string, Value> | undefined
  markOf: (n: Node<T>) => RowMark | undefined
  flash: (n: Node<T>, c: AnyCol) => string | undefined
  cursor: { key: string; col: string } | null
  /** the selected lines (a block) */
  selected: ReadonlySet<string>
  /** the style rules of the crosshair, the selected block and the live changes */
  styleText: string
  actions: ColumnActions
  /** a header's funnel, for the columns that filter */
  filterFor?: (table: number, col: string) => ColumnFilter | null
  onMove: (move: Move, extend: boolean, page: number) => { key: string; col: string } | null
  onPick: (key: string, col: string, extend: boolean) => void
  onToggle: (key: string) => void
  /** Alt Shift 1–9: every group open down to that level */
  onOpenTo?: (depth: number) => void
  onActivate: (key: string) => void
  onSelectAll: () => void
  onCopy: (withCaptions: boolean) => void
  onEscape: () => boolean
  /** the focus came into the grid, or left it */
  onFocusChange: (focused: boolean) => void
  /** the focus came to the rows themselves (Tab, a click): the cursor starts if there is none */
  onEnter: () => void
  rowMenu?: (n: Node<T>) => RowAction[]
  /** a sub-table's own tools: its columns, its export */
  onTitle?: (item: BandItem<Node<T>>, action: TitleAction) => void
  exportUnder: ExportUnder<T>
  /** shown in place of the rows when there are none */
  empty?: ReactNode
  /** given on a phone */
  phone?: PhoneUse<T>
  /** the scroller's height rule (the card's flex, or a fixed height) */
  className?: string
}

const KEY_MOVES: Record<string, Move> = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right', PageUp: 'pageUp', PageDown: 'pageDown' }

/** The lines of a table just opened on a phone that come into view with its row. */
const OPENED_LINES = 4

export function Surface<T>(p: SurfaceProps<T>) {
  const { items, tables, sizes, index, cursor, phone } = p
  const headH = sizes.head
  const rowH = sizes.rows[p.headTable] ?? sizes.foot
  const footH = p.foot.length * sizes.foot
  const boxed = !!p.boxed
  const gap = boxed ? BOX_GAP : 0
  const step = phone ? PHONE_INDENT : INDENT
  const offsets = useMemo(() => offsetsOf(lineHeights(items, sizes, gap)), [items, sizes, gap])
  const { ref, view, onScroll, room, first, last, leftOf } = useScreen({ offsets, head: headH, foot: footH, line: Math.min(rowH, ...sizes.rows) })
  const indentOf = useCallback((depth: number) => depth * step, [step])
  const canvasW = useMemo(() => {
    let w = tables[p.headTable]?.spans.width ?? 0
    for (const it of items) {
      const t = tables[it.table]
      if (t) w = Math.max(w, indentOf(it.depth) + t.spans.width)
    }
    return w
  }, [items, tables, indentOf, p.headTable])

  // a lane's place across for a scroll step (lines compare it field by field, so an unchanged lane draws nothing)
  const laneOf = (table: number, indent: number, left = view.left): LaneGeom => {
    const t = tables[table]
    if (!t) return { indent, stick: indent, from: 0, to: 0 }
    const stick = Math.min(indent, view.w - t.spans.width)
    const at = indent - laneScroll(t.spans, indent, view.w, left)
    const { from, to } = visibleColumns(t.spans, -at, view.w + LEFT_STEP, COLUMN_MARGIN)
    return { indent, stick, from, to }
  }

  // the band being read: its title and header stay at the top, under the grid's own captions. On a phone its title
  // stands in their place, as it has no line of its own in the list
  const stuck = stuckBand(items, offsets, view.top, sizes.title, headH)
  const bandTitle = stuck ? items[stuck.band] : undefined
  const stuckTitleH = phone ? headH : sizes.title
  /** px of the rows that a band's title and header cover while they stay at the top */
  const block = sizes.title + headH

  // the cursor's line comes into view (below the header and a stuck band header, above the totals), and its column
  // beside its lane's pinned columns; `rowStart` (Home) scrolls back to the row's start
  const reveal = useCallback(
    (key: string, col: string, rowStart = false) => {
      const el = ref.current
      const i = index.get(key)
      if (!el || i === undefined) return
      const it = items[i]
      if (!it) return
      const top = offsets.start(i)
      const bottom = top + offsets.size(i)
      const covered = it.band >= 0 ? block : 0
      const viewTop = el.scrollTop + covered
      const viewBottom = el.scrollTop + el.clientHeight - headH - footH
      if (top < viewTop) el.scrollTop = Math.max(0, top - covered)
      else if (bottom > viewBottom) el.scrollTop = bottom - (el.clientHeight - headH - footH)
      const t = tables[it.table]
      const c = t ? t.cols.findIndex((x) => x.id === col) : -1
      if (!t || c < 0) return
      const left = revealInLane(t.spans, c, el.scrollLeft, indentOf(it.depth), el.clientWidth, rowStart)
      if (left !== el.scrollLeft) el.scrollLeft = left
    },
    [ref, index, items, offsets, tables, indentOf, headH, footH, block],
  )

  const latest = useLatest(p)
  // a caption the keys walked to comes out from under its lane's pinned captions and a band's indent (one handler for
  // every header, so the memoised lines keep it across ticks)
  const revealHead = useCallback(
    (table: number, col: string, indent: number) => {
      const el = ref.current
      const t = latest.current.tables[table]
      const c = t ? t.cols.findIndex((x) => x.id === col) : -1
      if (!el || !t || c < 0) return
      const left = revealInLane(t.spans, c, el.scrollLeft, indent, el.clientWidth)
      if (left !== el.scrollLeft) el.scrollLeft = left
    },
    [ref, latest],
  )
  // the line just opened on a phone: its table comes into view once it is drawn
  const opened = useRef<string | null>(null)
  /** Opens or closes the table under a line; on a phone a line with none shows its every column. */
  const openLine = useCallback(
    (key: string) => {
      const { items, index, phone, onToggle } = latest.current
      const it = items[index.get(key) ?? -1]
      if (phone && it?.kind === 'row') {
        if (!it.canOpen) return phone.onDetails(key)
        if (!it.open) opened.current = key
      }
      onToggle(key)
    },
    [latest],
  )
  // A click on a line's triangle (on a phone its name) takes the cursor there too, so the arrows go on from that line
  // (the triangle keeping the focus would leave them to the browser's scroll).
  const onName = useCallback(
    (key: string) => {
      const { items, index, tables, onPick } = latest.current
      const it = items[index.get(key) ?? -1]
      const col = it && tables[it.table]?.cols[0]?.id
      ref.current?.focus({ preventScroll: true })
      if (col !== undefined) onPick(key, col, false)
      openLine(key)
    },
    [latest, ref, openLine],
  )
  useLayoutEffect(() => {
    const key = opened.current
    opened.current = null
    const el = ref.current
    const i = key === null ? undefined : index.get(key)
    if (!el || i === undefined) return
    const end = Math.min(items.length - 1, i + OPENED_LINES + 1)
    const below = offsets.start(end) + offsets.size(end) - (el.scrollTop + el.clientHeight - headH - footH)
    // never so far that the row itself would leave
    const by = Math.min(below, offsets.start(i) - el.scrollTop - (items[i]!.band >= 0 ? block : 0))
    if (by > 0) el.scrollBy({ top: by, behavior: window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth' })
  }, [items, index, offsets, ref, headH, footH, block])
  /** The band being read closes, and the row that opened it comes back into view. */
  const closeBand = () => {
    const owner = bandTitle?.kind === 'title' ? items[bandTitle.owner] : undefined
    const col = owner && tables[owner.table]?.cols[0]?.id
    if (!owner || col === undefined) return
    reveal(owner.key, col)
    onName(owner.key)
  }

  const firstLine = useMemo(() => items.find((it) => it.kind === 'row')?.key, [items])
  // Down from the header: back to the rows
  const focusRows = useCallback(() => ref.current?.focus(), [ref])
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    // keys of a menu or a control inside the grid are theirs
    if (e.target !== e.currentTarget) return
    const page = Math.max(1, Math.floor((view.h - headH - footH) / rowH) - 1)
    const move: Move | undefined =
      KEY_MOVES[e.key] ?? (e.key === 'Home' ? (e.ctrlKey ? 'top' : 'home') : e.key === 'End' ? (e.ctrlKey ? 'bottom' : 'end') : undefined)
    if (move) {
      e.preventDefault()
      // Up on the first line goes into the header, on the cursor's column
      if (move === 'up' && !e.shiftKey && cursor && firstLine !== undefined && cursor.key === firstLine) {
        const head = ref.current?.querySelector<HTMLElement>(`[data-hc="${p.headTable}:${CSS.escape(cursor.col)}"] [data-hk]`) ?? ref.current?.querySelector<HTMLElement>('[data-hk]')
        if (head) {
          head.focus()
          return
        }
      }
      const to = p.onMove(move, e.shiftKey, page)
      // Home and Ctrl Home go back to the row's start, also when its first column is pinned
      if (to) reveal(to.key, to.col, move === 'home' || move === 'top')
      return
    }
    if (e.altKey && e.shiftKey && /^Digit[1-9]$/.test(e.code) && p.onOpenTo) {
      e.preventDefault()
      p.onOpenTo(Number(e.code.slice(5)))
      return
    }
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 'a') {
      e.preventDefault()
      p.onSelectAll()
      return
    }
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 'c') {
      e.preventDefault()
      p.onCopy(e.shiftKey)
      return
    }
    if (e.key === 'Enter' && cursor) {
      e.preventDefault()
      if (phone) openLine(cursor.key)
      else p.onActivate(cursor.key)
      return
    }
    if (e.key === ' ' && cursor) {
      e.preventDefault()
      p.onToggle(cursor.key)
      return
    }
    if (e.key === 'Escape' && p.onEscape()) {
      e.preventDefault()
      return
    }
    if (((e.key === 'F10' && e.shiftKey) || e.key === 'ContextMenu') && cursor) {
      e.preventDefault()
      const cell = ref.current?.querySelector<HTMLElement>(`[data-k="${CSS.escape(cursor.key)}"] [data-c="${CSS.escape(cursor.col)}"]`)
      const r = cell?.getBoundingClientRect()
      if (cell && r) cell.dispatchEvent(new globalThis.MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.left + 8, clientY: r.bottom, button: 2 }))
    }
  }

  // the cell under a pointer: its line's key and its column
  const cellAt = (target: EventTarget | null): { key: string; col: string } | null => {
    const el = target as HTMLElement | null
    const c = el?.closest<HTMLElement>('[data-c]')
    const k = el?.closest<HTMLElement>('[data-k]')
    return c?.dataset.c && k?.dataset.k !== undefined ? { key: k.dataset.k, col: c.dataset.c } : null
  }
  const dragging = useRef(false)
  useEffect(() => {
    const up = () => (dragging.current = false)
    window.addEventListener('mouseup', up)
    return () => window.removeEventListener('mouseup', up)
  }, [])
  // The focus is in the grid while anything in it has it: the rows, a caption, or a menu one of them opened (a menu's
  // focus events come up here although it is drawn elsewhere). Leaving is told a moment later, once the focus is where
  // it goes; a window sent to the background keeps its focus, so the cursor stays lit on a second screen.
  const leaving = useRef<ReturnType<typeof setTimeout> | null>(null)
  const stay = useCallback(() => {
    if (leaving.current) clearTimeout(leaving.current)
    leaving.current = null
  }, [])
  useEffect(() => stay, [stay])
  const onMouseDown = (e: MouseEvent) => {
    if (e.button !== 0) return
    const at = cellAt(e.target)
    if (!at) return
    if (e.shiftKey) e.preventDefault()
    dragging.current = true
    p.onPick(at.key, at.col, e.shiftKey)
  }
  const onMouseOver = (e: MouseEvent) => {
    if (!dragging.current || e.buttons !== 1) return
    const at = cellAt(e.target)
    if (at) p.onPick(at.key, at.col, true)
  }

  const [menuKey, setMenuKey] = useState<string | null>(null)
  // a right-click on a totals cell: its table and column (the menu then picks what the totals show)
  const [menuFoot, setMenuFoot] = useState<{ table: number; col: string } | null>(null)
  const footAt = (target: EventTarget | null): { table: number; col: string } | null => {
    const el = target as HTMLElement | null
    const lane = el?.closest<HTMLElement>('[data-foot]')
    const c = el?.closest<HTMLElement>('[data-c]')
    return lane && c?.dataset.c ? { table: Number(lane.dataset.foot), col: c.dataset.c } : null
  }
  const footCol = menuFoot ? tables[menuFoot.table]?.all.find((c) => c.id === menuFoot.col) : undefined
  const totalsMenu = footCol && menuFoot ? <TotalsMenuItems col={footCol} onPick={(s) => p.actions.summary(menuFoot.table, footCol.id, s)} /> : null
  const menuItem = menuKey !== null ? items[index.get(menuKey) ?? -1] : undefined
  const menuTable = menuItem ? tables[menuItem.table] : undefined

  // Where the wide grid opens a menu (a right-click), a finger held on a phone shows the line's every column, or the
  // sheet of a totals cell's column. Lifting that finger is no tap.
  const held = useRef(false)
  const onHold = (target: EventTarget | null) => {
    const foot = footAt(target)
    const at = foot ? null : cellAt(target)
    if (foot) p.actions.open(foot.table, foot.col)
    else if (at) {
      ref.current?.focus({ preventScroll: true })
      p.onPick(at.key, at.col, false)
      phone?.onDetails(at.key)
    } else return
    held.current = true
  }

  // a line's live-change marks in one string (its flashing columns' marks), so an unchanged line is not drawn again
  const flashSig = (it: BandItem<Node<T>>, t: TableView<T>): string => {
    if (it.kind !== 'row') return ''
    let sig = ''
    for (const c of t.cols) if (c.changes) sig += `${p.flash(it.row, c) ?? ''}|`
    return sig
  }
  const nodes: ReactNode[] = []
  for (let i = first; i <= last; i++) {
    const it = items[i]
    const t = it ? tables[it.table] : undefined
    if (!it || !t) continue
    const own = bandLineHeight(it, sizes)
    // a title or totals the sizes give no line
    if ((it.kind === 'title' || it.kind === 'foot') && !own) continue
    const lane = laneOf(it.table, indentOf(it.depth), leftOf(i))
    nodes.push(
      <Line
        key={it.key}
        item={it}
        band={bandId(it)}
        index={i}
        top={offsets.start(i)}
        height={offsets.size(i)}
        ownH={own}
        width={canvasW}
        viewW={view.w}
        table={t}
        ranges={p.ranges[it.table]}
        lane={lane}
        step={step}
        boxed={boxed}
        selected={it.kind === 'row' && p.selected.has(it.key)}
        mark={it.kind === 'row' ? p.markOf(it.row) : undefined}
        values={it.kind === 'foot' ? p.footOf(i) : undefined}
        flash={p.flash}
        flashSig={flashSig(it, t)}
        onToggle={onName}
        onTitle={p.onTitle}
        actions={p.actions}
        filterFor={p.filterFor}
        onHeadLeave={focusRows}
        onHeadReveal={revealHead}
        phone={phone}
      />,
    )
  }
  const headTable = tables[p.headTable]
  const headLane = laneOf(p.headTable, 0)
  const stuckOwner = bandTitle?.kind === 'title' ? items[bandTitle.owner] : undefined
  const stuckGroup = stuckOwner?.kind === 'row' ? stuckOwner.row.level : undefined
  // the lines stuck under the list (the totals, the page's own) are rows of the treegrid too
  const footRows = headTable && items.length > 0 ? p.foot.length : 0

  return (
    <div
      ref={ref}
      data-grid={p.gid}
      role="treegrid"
      aria-label={p.label}
      aria-rowcount={HEAD_ROW + items.length + footRows}
      aria-colcount={headTable?.cols.length ?? 0}
      tabIndex={0}
      className={cn(SCROLLER, phone && PHONE_SCROLLER, p.className)}
      onScroll={onScroll}
      onKeyDown={onKeyDown}
      onMouseDown={onMouseDown}
      onMouseOver={onMouseOver}
      onPointerDownCapture={() => {
        held.current = false
      }}
      onClickCapture={(e) => {
        if (!held.current) return
        held.current = false
        e.preventDefault()
        e.stopPropagation()
      }}
      onDoubleClick={(e) => {
        const at = phone ? null : cellAt(e.target)
        if (at) p.onActivate(at.key)
      }}
      onFocus={(e) => {
        stay()
        p.onFocusChange(true)
        if (e.target === e.currentTarget) p.onEnter()
      }}
      onBlur={() => {
        stay()
        leaving.current = setTimeout(() => {
          if (!ref.current?.contains(document.activeElement)) p.onFocusChange(false)
        })
      }}
    >
      <style>{p.styleText}</style>
      {headTable && (
        <div className="sticky top-0 z-[3]" style={{ width: canvasW, height: headH }}>
          {/* the captions' own row: the stuck band below holds rows of its own */}
          <div role="row" aria-rowindex={HEAD_ROW}>
            <HeaderLane table={headTable} lane={headLane} height={headH} actions={p.actions} filterFor={p.filterFor} band="" onLeave={focusRows} onReveal={revealHead} phone={!!phone} />
          </div>
          {stuck && (
            <div className={STUCK_BAND} style={{ top: phone ? 0 : headH, width: canvasW, height: phone ? headH + stuck.shown : stuck.shown }} aria-hidden={!phone}>
              {phone && stuckGroup && bandTitle && (
                // the band's title, as a row with one cell across its table
                <div role="row" aria-rowindex={lineRow(stuck.band)}>
                  <div role="gridcell" aria-colspan={tables[bandTitle.table]?.cols.length}>
                    <StuckTitle before={pathWords(stuckGroup.path.slice(0, -1))} names={phone.namesOf(stuckGroup)} width={view.w} height={stuckTitleH} onClose={closeBand} />
                  </div>
                </div>
              )}
              {(phone ? [stuck.band + 1] : [stuck.band, stuck.band + 1]).map((i) => {
                const it = items[i]!
                const t = tables[it.table]
                const title = it.kind === 'title'
                return t ? (
                  <Line
                    // one title and one header for every band that passes: they change with it instead of being built
                    // again at each band's edge
                    key={it.kind}
                    item={it}
                    band={bandId(it)}
                    index={i}
                    top={title ? 0 : stuckTitleH}
                    height={title ? stuckTitleH : headH}
                    ownH={stuckTitleH}
                    width={canvasW}
                    viewW={view.w}
                    table={t}
                    ranges={p.ranges[it.table]}
                    lane={laneOf(it.table, indentOf(it.depth))}
                    step={step}
                    boxed={false}
                    selected={false}
                    mark={undefined}
                    values={undefined}
                    flash={p.flash}
                    flashSig=""
                    onToggle={onName}
                    onTitle={p.onTitle}
                    actions={p.actions}
                    filterFor={p.filterFor}
                    onHeadLeave={focusRows}
                    onHeadReveal={revealHead}
                    phone={phone}
                  />
                ) : null
              })}
            </div>
          )}
        </div>
      )}
      <ContextMenu
        onOpenChange={(open, d) => {
          const target = d.event?.target ?? null
          if (phone) {
            d.cancel()
            if (open) onHold(target)
            return
          }
          // a band's totals line: what its column totals show
          const foot = open ? footAt(target) : null
          setMenuFoot(foot)
          if (foot) {
            setMenuKey(null)
            return
          }
          const at = cellAt(target)
          const key = at?.key ?? null
          const it = key !== null ? items[index.get(key) ?? -1] : undefined
          if (open && it?.kind !== 'row') {
            d.cancel()
            return
          }
          // a right click outside the selected lines moves the cursor there first, so Copy copies what was clicked
          if (open && at && !p.selected.has(at.key)) p.onPick(at.key, at.col, false)
          setMenuKey(open ? key : null)
        }}
      >
        <ContextMenuTrigger
          render={<div className="relative" style={{ height: offsets.total, width: canvasW }} />}
        >
          <Screen top={headH} offsets={offsets} room={room} shift={view.top}>
            {nodes}
          </Screen>
        </ContextMenuTrigger>
        <ContextMenuContent className="w-60">
          {totalsMenu}
          {!totalsMenu && menuItem?.kind === 'row' && menuTable && (
            <LineMenu item={menuItem} table={menuTable} actions={p.rowMenu?.(menuItem.row) ?? []} exportUnder={p.exportUnder} onToggle={p.onToggle} onCopy={p.onCopy} />
          )}
        </ContextMenuContent>
      </ContextMenu>
      {items.length === 0 && p.empty && <div className="sticky left-0 w-full">{p.empty}</div>}
      {headTable && p.foot.length > 0 && items.length > 0 && (
        <ContextMenu
          onOpenChange={(open, d) => {
            const target = d.event?.target ?? null
            if (phone) {
              d.cancel()
              if (open) onHold(target)
              return
            }
            const foot = open ? footAt(target) : null
            if (open && !foot) d.cancel()
            setMenuFoot(foot)
          }}
        >
          <ContextMenuTrigger render={<div className="sticky bottom-0 z-[3]" style={{ width: canvasW }} />}>
            {p.foot.map((f, k) => (
              <FooterLane key={f.id} line={f} row={lineRow(items.length + k)} table={headTable} lane={headLane} height={sizes.foot} phone={!!phone} />
            ))}
          </ContextMenuTrigger>
          <ContextMenuContent className="w-56">{totalsMenu}</ContextMenuContent>
        </ContextMenu>
      )}
    </div>
  )
}
