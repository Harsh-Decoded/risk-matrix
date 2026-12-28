// One line of the list: a data or group row, or a sub-table's title, header or totals line. A line is a gutter (the
// band's indent, stuck at the left, carrying the rails of the bands around it) and one lane: the table's cells laid out
// by a grid template (the pinned columns, a spacer for the columns scrolled out at the left, the columns in view). The
// lane stays in view while the grid scrolls sideways: a narrow sub-table never leaves the screen, a wide one moves
// until its last column shows. Bands draw a sub-table as lines tied by a rail; boxes draw it framed, with a gap above
// and below. Lines are memoised: scrolling draws only the lines that come into view. On a phone a line's first cell is
// one button with its name, every other pinned column a cell of its own, and words take two lines.
import { memo, type ComponentProps, type CSSProperties, type ReactNode } from 'react'
import { Columns3CogIcon, FileSpreadsheetIcon, PlayIcon } from 'lucide-react'
import type { Value } from '@/grid/core/expr'
import type { RowMark } from '../core/rowMark'
import { cn } from '@/lib/utils'
import type { BandItem } from '../core/bands'
import type { Node } from '../core/modes'
import { ROWS_TABLE } from '../core/sheet'
import { totalsText } from '../core/totals'
import { totalLabel } from '../core/words'
import { ExportMenu } from './ExportMenu'
import type { ColumnActions } from './columnActions'
import { HeaderLane } from './HeaderLane'
import type { ColumnFilter } from './FilterPopover'
import type { AnyCol, CellLook, Ranges, TableView } from './tableView'
import { useOnUse } from './useOnUse'
import { cellPlace, laneColumns, laneTemplate, lineRow, type LaneGeom } from './lane'
import {
  BAND_RAIL,
  BAND_SPACE,
  BAND_TITLE,
  BOX_FOOT,
  BOX_FRAME,
  BOX_GAP,
  BOX_TITLE,
  CELL,
  FIGURE,
  FOOT_CELL,
  GROUND,
  JOINED,
  JOINED_PART,
  MARK_BANG,
  PINNED,
  PIN_EDGE,
  RAIL_COLOUR,
  RAIL_PX,
  TITLE_TOOL,
  TOTALS_WORD,
  TRIANGLE,
  TRIANGLE_OPEN, MARK_TEXT, MARK_GROUND } from './look'
import { JOINED_WORDS, PHONE_CELL, WRAPPED } from './phone/look'
import { PhoneName } from './phone/PhoneCells'
import type { PhoneUse } from './phone/phoneUse'
import { nameParts } from './phone/pinned'

/** The rails of the bands around a line (all but its own, which is its lane's edge), as the gutter's background. */
function rails(depth: number, step: number): string | undefined {
  const parts: string[] = []
  for (let k = 1; k < depth; k++) {
    const x = k * step
    parts.push(`linear-gradient(to right, transparent ${x}px, ${RAIL_COLOUR} ${x}px, ${RAIL_COLOUR} ${x + RAIL_PX}px, transparent ${x + RAIL_PX}px)`)
  }
  return parts.length ? parts.join(', ') : undefined
}

/** The band's indent, stuck at the left over anything scrolling under it. */
function Gutter({ indent, depth, step, height }: { indent: number; depth: number; step: number; height: number }) {
  if (indent <= 0) return null
  return <div aria-hidden className={cn(BAND_SPACE, 'z-[2] shrink-0')} style={{ position: 'sticky', left: 0, width: indent, height, backgroundImage: rails(depth, step) }} />
}

/** A sub-table's own tools: its columns, its export (itself alone, or with every level below it). */
export type TitleAction = 'columns' | 'export' | 'export-below'

type LineProps<T> = {
  item: BandItem<Node<T>>
  /** the band the line belongs to (bandId): its lane carries it, so the cursor's column lights inside its band only */
  band: string
  index: number
  top: number
  height: number
  /** a title's or totals' own height (a box has a gap beside it) */
  ownH: number
  width: number
  /** the window's width: a title stays at the band's indent and fits the window */
  viewW: number
  table: TableView<T>
  /** the span of the table's barred or scaled columns */
  ranges: Ranges | undefined
  lane: LaneGeom
  /** px a sub-table stands right of the row that opened it */
  step: number
  /** sub-tables drawn as framed boxes (else as bands tied by a rail) */
  boxed: boolean
  selected: boolean
  mark: RowMark | undefined
  /** a totals line's figures (by column id) */
  values: Record<string, Value> | undefined
  /** the live-change mark of a cell (`data-fl`), if it shows one */
  flash: (n: Node<T>, c: AnyCol) => string | undefined
  /** the line's live-change marks in one string: a line redraws when they change, not when `flash` is a new function */
  flashSig: string
  /** a click on the line's triangle (on a phone a tap on its name) */
  onToggle: (key: string) => void
  /** a sub-table's own tools (its title line) */
  onTitle?: (item: BandItem<Node<T>>, action: TitleAction) => void
  /** a sub-table's header: the same sort, menu, filter and width handles as the grid's own */
  actions: ColumnActions
  filterFor?: (table: number, col: string) => ColumnFilter | null
  /** a sub-table's header: Down goes back to the rows, as from the grid's own */
  onHeadLeave?: () => void
  /** a sub-table's header: the caption the keys walked to comes out from under the pinned captions */
  onHeadReveal?: (table: number, col: string, indent: number) => void
  phone?: PhoneUse<T>
}

function LineInner<T>(p: LineProps<T>) {
  const { item, table, lane, height, step, boxed, phone } = p
  const inBand = item.band >= 0
  const style: CSSProperties = { position: 'absolute', top: p.top, left: 0, height, width: p.width, display: 'flex' }
  const space = inBand ? BAND_SPACE : ''
  const frame = !inBand ? '' : boxed ? BOX_FRAME : BAND_RAIL
  const laneBase: CSSProperties = { position: 'sticky', left: lane.stick, width: table.spans.width, flex: 'none' }
  const gutter = <Gutter indent={lane.indent} depth={item.depth} step={step} height={height} />

  if (item.kind === 'title') {
    return (
      <div role="row" aria-rowindex={lineRow(p.index)} style={style} className={space}>
        {gutter}
        <div
          role="gridcell"
          aria-colspan={table.cols.length}
          className={cn(boxed ? BOX_TITLE : BAND_TITLE, frame)}
          style={{ position: 'sticky', left: lane.indent, flex: 'none', width: Math.max(200, Math.min(table.spans.width, p.viewW - lane.indent)), height: p.ownH, marginTop: boxed ? BOX_GAP : 0 }}
        >
          <span className="truncate">{item.text}</span>
          {p.onTitle && (
            <span className="ml-auto flex shrink-0 items-center gap-1.5">
              <TitleTool label="Columns of this table" onClick={() => p.onTitle?.(item, 'columns')}>
                <Columns3CogIcon className="size-3.5" />
              </TitleTool>
              {table.key === ROWS_TABLE ? (
                <TitleTool label="Export this table" onClick={() => p.onTitle?.(item, 'export')}>
                  <FileSpreadsheetIcon className="size-3.5" />
                </TitleTool>
              ) : (
                <TitleExport onExport={(below) => p.onTitle?.(item, below ? 'export-below' : 'export')} />
              )}
            </span>
          )}
        </div>
      </div>
    )
  }
  if (item.kind === 'head') {
    return (
      <div role="row" aria-rowindex={lineRow(p.index)} style={style} className={space}>
        {gutter}
        <HeaderLane
          table={table}
          lane={lane}
          height={height}
          actions={p.actions}
          filterFor={p.filterFor}
          band={p.band}
          className={frame}
          onLeave={p.onHeadLeave}
          onReveal={p.onHeadReveal}
          phone={!!phone}
        />
      </div>
    )
  }
  const cols = laneColumns(table, lane.from, lane.to)
  const tpl = laneTemplate(table, lane.from, lane.to)
  const lastPinned = table.spans.pinned - 1
  const edge = (i: number) => cn(i < table.spans.pinned && PINNED, i === lastPinned && PIN_EDGE)
  if (item.kind === 'foot') {
    return (
      <div role="row" aria-rowindex={lineRow(p.index)} style={style} className={space}>
        {gutter}
        <div data-t={table.index} data-b={p.band} data-foot={table.index} className={cn('grid', frame, boxed && BOX_FOOT)} style={{ ...laneBase, height: p.ownH, gridTemplateColumns: tpl }}>
          {cols.map(([c, i], n) => {
            const v = p.values?.[c.id] ?? null
            const shown = totalsText(c.summary, v, (x) => table.text({ i: 0 }, c, x))
            // the words go in the table's first column (not whichever is drawn first), never over a total
            const label = i === 0 && (v === null || !c.figure) ? totalLabel(item.rows.length) : undefined
            return (
              <div
                key={c.id}
                role="gridcell"
                data-c={c.id}
                className={cn(FOOT_CELL, c.figure && FIGURE, c.summary !== 'count' && table.tone(c, v), edge(i))}
                style={cellPlace(table, lane, i, n)}
                title={label ?? (phone ? undefined : 'Right-click: what the total shows')}
              >
                {label !== undefined ? (
                  phone ? (
                    <span className={WRAPPED}>{label}</span>
                  ) : (
                    label
                  )
                ) : (
                  <>
                    {shown.word && <span className={TOTALS_WORD}>{shown.word}</span>}
                    {shown.text}
                  </>
                )}
              </div>
            )
          })}
        </div>
      </div>
    )
  }
  const node = item.row
  const rowGround = node.level ? GROUND : p.mark ? MARK_GROUND[p.mark.tone] : GROUND
  const rowLook = table.rowLook(node)
  return (
    <div
      role="row"
      aria-rowindex={lineRow(p.index)}
      aria-expanded={item.canOpen ? item.open : undefined}
      aria-level={item.depth + 1}
      aria-selected={p.selected || undefined}
      data-k={item.key}
      data-sel={p.selected || undefined}
      data-odd={p.index % 2 === 1 || undefined}
      style={style}
      className={space}
    >
      {gutter}
      <div data-t={table.index} data-b={p.band} className={cn('grid', frame)} style={{ ...laneBase, height, gridTemplateColumns: tpl }}>
        {cols.map(([c, i], n) => {
          const v = table.value(node, c)
          const text = table.text(node, c, v)
          const custom = table.custom(node, c, v, text)
          const look: CellLook | null = table.look(node, c, v, p.ranges)
          const joined = c.joined?.length ? c.joined.map((j) => table.text(node, j, table.value(node, j))) : null
          // the triangle and the mark belong to the table's first column, not to the first one drawn (with nothing pinned,
          // that is whichever column the scroll reached)
          const content =
            i === 0 ? (
              phone ? (
                <PhoneName
                  parts={nameParts(table, node, phone.namesOf)}
                  canOpen={item.canOpen}
                  open={item.open}
                  mark={p.mark}
                  onTap={() => p.onToggle(item.key)}
                />
              ) : (
                <FirstCell item={item} text={text} custom={custom} joined={joined} mark={p.mark} onToggle={p.onToggle} />
              )
            ) : phone && !c.figure ? (
              <span className={WRAPPED}>
                {custom ?? text}
                {joined && <span className={JOINED_WORDS}> {joined.join(' ')}</span>}
              </span>
            ) : (
              withJoined(custom ?? text, joined)
            )
          return (
            <div
              key={c.id}
              role="gridcell"
              aria-colindex={i + 1}
              data-c={c.id}
              data-fl={p.flash(node, c)}
              className={cn(CELL, phone && i > 0 && !c.locked && PHONE_CELL, rowLook?.ground ?? rowGround, c.figure && FIGURE, c.align, table.tone(c, v), rowLook?.text, look?.className, edge(i))}
              style={{ ...cellPlace(table, lane, i, n), ...look?.style }}
              title={i > 0 && !phone && custom === undefined ? (joined ? [text, ...joined].join(' ') : text) : undefined}
            >
              {content}
            </div>
          )
        })}
      </div>
    </div>
  )
}

/** A host cell's own content, then the columns joined into it (the client code, then the name in grey). */
function withJoined(own: ReactNode, joined: readonly string[] | null): ReactNode {
  if (!joined) return own
  return (
    <span className={JOINED}>
      <span className="shrink-0">{own}</span>
      {joined.map((t, k) => (
        <span key={k} className={JOINED_PART}>
          {t}
        </span>
      ))}
    </span>
  )
}

/** A small icon button in a title line; the rest of its props come from the menu it opens, when it opens one. */
function TitleTool({ label, children, ...props }: ComponentProps<'button'> & { label: string }) {
  return (
    <button type="button" {...props} tabIndex={-1} className={TITLE_TOOL} title={label} aria-label={label}>
      {children}
    </button>
  )
}

/** The export of a sub-table that has levels below it: itself alone, or with them. */
function TitleExport({ onExport }: { onExport: (below: boolean) => void }) {
  const menu = useOnUse('menu')
  const button = (
    <TitleTool label="Export this table" {...(menu.used ? undefined : menu.button)}>
      <FileSpreadsheetIcon className="size-3.5" />
    </TitleTool>
  )
  return menu.used ? <ExportMenu own="This table only" onExport={onExport} trigger={button} open={menu.open} onOpenChange={menu.set} /> : button
}

/** The first cell of a line: the triangle of a line that opens, the "!" of a marked row. */
function FirstCell<T>(p: {
  item: Extract<BandItem<Node<T>>, { kind: 'row' }>
  text: string
  custom: ReactNode | undefined
  joined: readonly string[] | null
  mark: RowMark | undefined
  onToggle: (key: string) => void
}) {
  const { item } = p
  const opener = item.canOpen ? (
    <button
      type="button"
      tabIndex={-1}
      aria-label={item.open ? 'Close' : 'Open'}
      className="inline-flex size-3.5 shrink-0 items-center justify-center"
      onMouseDown={(e) => e.stopPropagation()}
      onClick={(e) => {
        e.stopPropagation()
        p.onToggle(item.key)
      }}
    >
      <PlayIcon className={cn(TRIANGLE, item.open && TRIANGLE_OPEN)} />
    </button>
  ) : null
  return (
    <span className="flex h-full min-w-0 items-center gap-1" title={p.text}>
      {opener}
      {p.mark && (
        <span className={cn(MARK_BANG, MARK_TEXT[p.mark.tone])} title={p.mark.reason}>
          !<span className="sr-only">{p.mark.reason}</span>
        </span>
      )}
      <span className="min-w-0 truncate">{withJoined(p.custom ?? p.text, p.joined)}</span>
    </span>
  )
}

/** Two lines show the same thing: same key and place, and the same group or the same data row object. */
function sameItem<T>(x: BandItem<Node<T>>, y: BandItem<Node<T>>): boolean {
  if (x === y) return true
  if (x.kind !== y.kind || x.key !== y.key || x.table !== y.table || x.depth !== y.depth || x.band >= 0 !== y.band >= 0) return false
  if (x.kind === 'row' && y.kind === 'row') return x.open === y.open && x.canOpen === y.canOpen && x.row.row === y.row.row && x.row.level === y.row.level
  if (x.kind === 'title' && y.kind === 'title') return x.text === y.text
  return x.kind === 'head'
}

const sameMark = (a: RowMark | undefined, b: RowMark | undefined) => a === b || (!!a && !!b && a.kind === b.kind && a.tone === b.tone && a.reason === b.reason)

function sameRanges(a: Ranges | undefined, b: Ranges | undefined): boolean {
  if (a === b) return true
  if (!a || !b || a.size !== b.size) return false
  for (const [k, r] of a) {
    const o = b.get(k)
    if (!o || o.min !== r.min || o.max !== r.max) return false
  }
  return true
}

/**
 * Lines redraw only when what they show changed. A live tick builds new line objects, a new flash lookup and new
 * ranges, so those are compared by what they hold: a data row whose object, marks and colours stayed the same is not
 * drawn again. The lane is compared by its fields (a new scroll gives a new object).
 */
function sameLine<T>(a: LineProps<T>, b: LineProps<T>): boolean {
  for (const k of Object.keys(b) as (keyof LineProps<T>)[]) {
    if (k === 'lane' || k === 'item' || k === 'flash' || k === 'mark' || k === 'ranges') continue
    if (a[k] !== b[k]) return false
  }
  const x = a.lane
  const y = b.lane
  return x.indent === y.indent && x.stick === y.stick && x.from === y.from && x.to === y.to && sameItem(a.item, b.item) && sameMark(a.mark, b.mark) && sameRanges(a.ranges, b.ranges)
}

export const Line = memo(LineInner, sameLine) as typeof LineInner
