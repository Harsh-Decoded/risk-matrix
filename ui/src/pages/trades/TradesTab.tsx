// Every trade that counts, the newest first. The tiles add them up by order system and filter the table. New trades come
// by themselves, unless somebody wants the list to stand still.
import { useMemo, useState } from 'react'
import { AppWindowIcon } from 'lucide-react'
import { StatusBadge } from '@/components/app/badges'
import { ErrorState } from '@/components/app/states'
import { InlineStat, Note } from '@/components/app/text'
import { FilterTile, FilterTiles, ToolbarToggle } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import type { RowAction } from '@/grid/types'
import { clientWindow } from '@/lib/clientWindow'
import { fmtClock, fmtDate, fmtInt } from '@/lib/format'
import { useClientNames } from '@/lib/server/clients'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useDayTrades } from './data'
import { sumsOf, type TradeRow, type TradeSum } from './rules'
import { tradesLook, tradesSchema } from './schema'

const NONE: TradeRow[] = []
const rowKey = (r: TradeRow) => String(r.id)
/** The tile of the trades without a client. No order system can be called this, because their names are not empty. */
const NOBODY = ''

const openClient = (r: TradeRow) => {
  if (r.client !== null) clientWindow.open(r.client)
}
const rowMenu = (r: TradeRow): RowAction[] => (r.client === null ? [] : [{ label: 'Open client', icon: AppWindowIcon, onSelect: () => openClient(r) }])

export function TradesTab() {
  const [isFollowing, setFollowing] = useState(true)
  const [tile, setTile] = useState<string | null>(null)
  const q = useDayTrades(isFollowing)
  const names = useClientNames()
  const schema = useMemo(() => tradesSchema(new Map(names.data?.clients.map((c) => [c.code, c.name]))), [names.data])
  const all = q.data?.rows ?? NONE
  const sums = useMemo(() => sumsOf(all), [all])
  // a tile that is not there any more filters nothing
  const hasTile = tile === NOBODY ? sums.nobody.trades > 0 : sums.sources.some(([name]) => name === tile)
  const picked = hasTile ? tile : null
  const rows = useMemo(() => {
    if (picked === null) return all
    return all.filter((r) => (picked === NOBODY ? r.client === null : r.source === picked))
  }, [all, picked])

  return (
    <>
      <PageToolbar>
        <ToolbarToggle pressed={isFollowing} onPressedChange={setFollowing}>
          New trades appear
        </ToolbarToggle>
        {q.data?.day && <Note>{fmtDate(q.data.day)}</Note>}
        {!isFollowing && <Note>The list stands still since {fmtClock(q.dataUpdatedAt)}.</Note>}
      </PageToolbar>
      <ErrorState error={q.error} what={all.length > 0 ? 'New trades are missing' : 'The trades are missing'} onRetry={() => void q.refetch()} />
      {all.length > 0 && (
        <FilterTiles aria-label="Order systems" value={picked === null ? [] : [picked]} onValueChange={([name]) => setTile(name ?? null)}>
          {sums.sources.map(([name, sum]) => (
            <SumTile key={name} value={name} title={name} sum={sum} />
          ))}
          {sums.nobody.trades > 0 && <SumTile value={NOBODY} title={<StatusBadge tone="warning">No client</StatusBadge>} who="Trade IDs" sum={sums.nobody} />}
        </FilterTiles>
      )}
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="trades"
          label="Trades"
          schema={schema}
          data={rows}
          rowKey={rowKey}
          viewKey={String(picked)}
          loading={q.isPending}
          builtIn={tradesLook}
          onRowClick={openClient}
          rowMenu={rowMenu}
          empty={q.data?.day === null ? 'No trading day is loaded yet' : 'No trade yet today'}
        />
      </div>
    </>
  )
}

const rupees = (amount: number) => `₹${fmtInt(Math.round(amount))}`

function SumTile({ value, title, who = 'Clients', sum }: { value: string; title: React.ReactNode; who?: string; sum: TradeSum }) {
  return (
    <FilterTile value={value}>
      <span>{title}</span>
      <span className="flex items-baseline gap-3">
        <span>
          <span className="font-mono text-base">{fmtInt(sum.trades)}</span> {sum.trades === 1 ? 'trade' : 'trades'}
        </span>
        <InlineStat label={who}>{fmtInt(sum.clients)}</InlineStat>
      </span>
      <span className="flex gap-3">
        <InlineStat label="Bought">{rupees(sum.bought)}</InlineStat>
        <InlineStat label="Sold">{rupees(sum.sold)}</InlineStat>
      </span>
    </FilterTile>
  )
}
