// A column's header filter: the funnel at the caption's right (dim; the primary colour with a dot while the column
// filters). Figures open the number filter (quick picks, a range bar, top / bottom N, more conditions); dates a
// condition line (operators in words) and their value list; words and ids the value list. Ticks keep the rows holding
// the ticked values; nothing ticked (or everything) filters nothing.
import { useMemo } from 'react'
import { FunnelIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { FieldTitle } from '@/components/ui/field'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { CondLine } from './CondLine'
import { NumberFilter } from './NumberFilter'
import type { Cond, FilterKind } from '@/lib/filters'
import type { NumberParts } from '../core/numberFilter'
import type { NumberFormat } from '../core/numberFormat'
import type { RankFilter } from '../core/sheet'
import { cn } from '@/lib/utils'
import type { ValueEntry } from '../core/valueIndex'
import { FUNNEL, FUNNEL_DOT, FUNNEL_IDLE, HEAD_TOOL_LIT } from './look'
import { useOnUse } from './useOnUse'
import { ValueList } from './ValueList'

/** What a column's funnel reads and changes (built by the grid for each header that filters). */
export type ColumnFilter = {
  field: string
  caption: string
  kind: FilterKind
  /** whether the column lists its values (words, dates, ids) */
  list: boolean
  /** whether the column takes a condition (figures, dates) */
  condition: boolean
  active: boolean
  cond: Cond | undefined
  /** the column's top / bottom N, if any */
  rank: RankFilter | undefined
  setRank: (r: Omit<RankFilter, 'field'> | null) => void
  /** a figure column's filter as its parts (quick pick, range, more conditions); none for other kinds */
  parts?: NumberParts
  setParts?: (p: NumberParts) => void
  /** a figure column's number format: its filter writes figures in rupees with its decimals and grouping */
  number?: NumberFormat
  /** the values of the rows every other filter keeps, with their counts (worked out when the funnel opens) */
  entries: () => ValueEntry[]
  /** the ticked values over a domain */
  ticked: (entries: readonly ValueEntry[]) => ReadonlySet<string>
  setCond: (c: Cond | null) => void
  setTicked: (entries: readonly ValueEntry[], ticked: ReadonlySet<string>) => void
  clear: () => void
}

export function FilterButton({ f, className, stop }: { f: ColumnFilter; className?: string; /** a keyboard stop of its header */ stop?: boolean }) {
  const list = useOnUse('dialog')
  const funnel = (
    <button
      type="button"
      tabIndex={-1}
      data-hk={stop ? 'filter' : undefined}
      aria-label={`Filter ${f.caption}${f.active ? ', filtered' : ''}`}
      title={`Filter ${f.caption}`}
      className={cn(FUNNEL, f.active ? HEAD_TOOL_LIT : FUNNEL_IDLE, className)}
      {...(list.used ? undefined : list.button)}
    >
      <span className="relative">
        <FunnelIcon className="size-3" />
        {f.active && <span className={FUNNEL_DOT} />}
      </span>
    </button>
  )
  if (!list.used) return funnel
  return (
    <Popover open={list.open} onOpenChange={list.set}>
      <PopoverTrigger render={funnel} />
      <PopoverContent align="start" className={f.parts ? 'w-96' : 'w-80'}>
        {list.open && <FilterBody f={f} />}
      </PopoverContent>
    </Popover>
  )
}

/** The filter itself, as the funnel's window and the phone's sheet show it. */
export function FilterBody({ f, quiet }: { f: ColumnFilter; /** the value search does not take the focus: on a phone that opens its keyboard over the list */ quiet?: boolean }) {
  const { parts, setParts } = f
  // a figure column reads its figures for its lowest and highest and its range bar
  const entries = useMemo(() => (f.list || parts ? f.entries() : []), [f, parts])
  const ticked = useMemo(() => f.ticked(entries), [f, entries])
  return (
    <div className="flex flex-col gap-2">
      {!quiet && <FieldTitle>{f.caption}</FieldTitle>}
      {parts && setParts ? (
        <NumberFilter f={f} parts={parts} setParts={setParts} entries={entries} />
      ) : (
        f.condition && <CondLine field={f.field} kind={f.kind} caption={f.caption} cond={f.cond} onChange={f.setCond} />
      )}
      {f.list && <ValueList entries={entries} ticked={ticked} onChange={(t) => f.setTicked(entries, t)} autoFocus={!quiet} />}
      <Button variant="outline" size="sm" disabled={!f.active} onClick={f.clear}>
        Clear filter
      </Button>
    </div>
  )
}
