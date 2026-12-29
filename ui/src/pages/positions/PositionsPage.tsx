// Client portfolio, All positions and Underlying view: every position of the day, live. The first opens as tables of
// clients and their underlyings, the second as one list, the third as tables of underlyings and their clients. All have
// the same columns, filters and actions.
import { useCallback, useMemo, useState } from 'react'
import { AppWindowIcon, ListFilterIcon, UserIcon, XIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { StatusBadge } from '@/components/app/badges'
import { ToolbarChoice, ToolbarChoiceItem, ToolbarToggle } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import type { GridColumn } from '@/grid/core/gridColumn'
import type { SheetBody } from '@/grid/core/sheet'
import { CLIENT_MARKS, positionMark } from '@/grid/schemas/clientMarks'
import type { RowAction } from '@/grid/types'
import { clientWindow } from '@/lib/clientWindow'
import { fmtInt } from '@/lib/format'
import { useBook } from '@/lib/live/live'
import type { PositionRow } from '@/lib/live/rows'
import { mtmBySegment, type SegmentMtm } from '@/lib/live/sums'
import { PageToolbar } from '@/workspace/PageToolbar'
import { EVERYTHING, isIdle, rowsWanted, type Wanted } from './rules'
import { allSchema, byClient, byUnderlying, portfolioSchema, underlyingSchema } from './schema'

const rowKey = (r: PositionRow) => r.key
const entityKey = (r: PositionRow) => r.client.code
const openClient = (r: PositionRow) => clientWindow.open(r.client.code)

export const PortfolioPage = () => <PositionsPage title="Client portfolio" gridId="positions.portfolio" schema={portfolioSchema} builtIn={byClient} withIdle />
export const AllPositionsPage = () => <PositionsPage title="All positions" gridId="positions.all" schema={allSchema} />
export const UnderlyingViewPage = () => <PositionsPage title="Underlying view" gridId="positions.underlyings" schema={underlyingSchema} builtIn={byUnderlying} />

type Props = {
  title: string
  gridId: string
  schema: GridColumn<PositionRow>[]
  builtIn?: Partial<SheetBody>
  /** clients without positions are listed too, because their funds count */
  withIdle?: boolean
}

function PositionsPage({ title, gridId, schema, builtIn, withIdle = false }: Props) {
  const book = useBook()
  const [wanted, setWanted] = useState(EVERYTHING)
  const change = useCallback((to: Partial<Wanted>) => setWanted((now) => ({ ...now, ...to })), [])
  const rows = useMemo(() => rowsWanted(book.positions, wanted, withIdle), [book.positions, wanted, withIdle])
  const segments = useMemo(() => mtmBySegment(book.positions), [book.positions])
  const underlying = wanted.underlying === null ? null : book.positions.find((r) => r.instrument?.underlying.id === wanted.underlying)?.instrument?.underlying.symbol

  const rowMenu = useCallback(
    (r: PositionRow): RowAction[] => {
      const { client, instrument } = r
      return [
        { label: 'Open client', icon: AppWindowIcon, onSelect: () => openClient(r) },
        { label: `Only client ${client.code}`, icon: UserIcon, onSelect: () => change({ client: client.code }) },
        ...(instrument
          ? [{ label: `Only underlying ${instrument.underlying.symbol}`, icon: ListFilterIcon, onSelect: () => change({ underlying: instrument.underlying.id }) }]
          : []),
      ]
    },
    [change],
  )

  return (
    <div className="flex h-full min-h-0 flex-col gap-2 p-2">
      <h1 className="sr-only">{title}</h1>
      <PageToolbar>
        <ToolbarChoice value={[wanted.segment || 'all']} onValueChange={([picked]) => change({ segment: !picked || picked === 'all' ? '' : String(picked) })} aria-label="Segment">
          <ToolbarChoiceItem value="all">All segments</ToolbarChoiceItem>
          {segments.map((s) => (
            <ToolbarChoiceItem key={s.code} value={s.code} aria-label={segmentInWords(s)} title={s.unknown > 0 ? segmentInWords(s) : undefined}>
              {s.name} {s.mtm !== null && <span className={s.mtm < 0 ? 'font-mono text-destructive' : 'font-mono text-success'}>{fmtInt(Math.round(s.mtm))}</span>}
              {s.unknown > 0 && <span className="text-warning">*</span>}
            </ToolbarChoiceItem>
          ))}
        </ToolbarChoice>
        <ToolbarToggle pressed={wanted.inBreachOnly} onPressedChange={(inBreachOnly) => change({ inBreachOnly })}>
          Only in breach
        </ToolbarToggle>
        <ToolbarToggle pressed={wanted.openOnly} onPressedChange={(openOnly) => change({ openOnly })}>
          Only open
        </ToolbarToggle>
        {wanted.client !== null && <FilterChip what="Client" name={wanted.client} onRemove={() => change({ client: null })} />}
        {wanted.underlying !== null && <FilterChip what="Underlying" name={underlying ?? ''} onRemove={() => change({ underlying: null })} />}
        {book.missingSources.map((source) => (
          <StatusBadge key={source} tone="destructive">
            {source}: trades cannot be read
          </StatusBadge>
        ))}
      </PageToolbar>
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId={gridId}
          title={title}
          label="Positions"
          schema={schema}
          data={rows}
          rowKey={rowKey}
          entityKey={entityKey}
          stubRow={isIdle}
          builtIn={builtIn}
          viewKey={JSON.stringify(wanted)}
          loading={!book.isKnown}
          onRowClick={openClient}
          rowTone={positionMark}
          rowMarkKinds={CLIENT_MARKS}
          rowMenu={rowMenu}
          empty={wanted === EVERYTHING ? 'Nobody has positions' : 'No position is like this'}
        />
      </div>
    </div>
  )
}

const segmentInWords = ({ name, mtm, unknown }: SegmentMtm) =>
  `${name}, MTM ${mtm === null ? 'not known' : fmtInt(Math.round(mtm))}${unknown > 0 && mtm !== null ? `, without ${fmtInt(unknown)} positions whose MTM is not known` : ''}`

/** A filter that a row's menu set, with the way to take it away. */
function FilterChip({ what, name, onRemove }: { what: string; name: string; onRemove: () => void }) {
  return (
    <Button variant="outline" size="sm" onClick={onRemove} aria-label={`${what} ${name}: show all again`}>
      {what} {name}
      <XIcon data-icon="inline-end" />
    </Button>
  )
}
