// The columns of the page Clients: the clients, the broker accounts, and who trades without being a client.
import { StatusBadge } from '@/components/app/badges'
import type { GridColumn } from '@/grid/core/gridColumn'
import { istTime } from '@/lib/format'
import { segmentName } from '@/lib/words'
import type { AccountFields, ClientFields, UnknownTrader } from '@/lib/server/types'
import { STATUS } from './rules'

export const clientsSchema: GridColumn<ClientFields>[] = [
  { id: 'code', header: 'Client', width: 110, value: (r) => r.code },
  { id: 'name', header: 'Name', width: 260, value: (r) => r.name },
  { id: 'status', header: 'Status', width: 110, value: (r) => STATUS[r.status].name, render: (r) => <StatusBadge tone={STATUS[r.status].tone}>{STATUS[r.status].name}</StatusBadge> },
  { id: 'pan', header: 'PAN', width: 80, hint: 'Only its last four characters.', value: (r) => r.pan },
  { id: 'broker_account', header: 'Broker account', width: 130, value: (r) => r.broker_account },
  { id: 'trade_ids', header: 'Trade IDs', width: 320, value: (r) => r.trade_ids || null },
]

/** `clients` counts the clients of an account. */
export const accountsSchema = (clients: ReadonlyMap<string, number>): GridColumn<AccountFields>[] => [
  { id: 'code', header: 'Broker account', width: 140, value: (r) => r.code },
  { id: 'name', header: 'Name', width: 260, value: (r) => r.name },
  { id: 'pan', header: 'PAN', width: 80, hint: 'Only its last four characters.', value: (r) => r.pan },
  { id: 'cross_margin', header: 'Cross margin', width: 110, value: (r) => (r.cross_margin ? 'Yes' : 'No') },
  { id: 'clients', header: 'Clients', kind: 'int', width: 80, value: (r) => clients.get(r.code) ?? 0 },
]

export const unknownSchema: GridColumn<UnknownTrader>[] = [
  { id: 'id', header: 'Trade ID', width: 130, value: (r) => r.id },
  { id: 'segments', header: 'Segments', width: 220, value: (r) => r.segments.map(segmentName).join(', ') },
  { id: 'trades', header: 'Trades today', kind: 'int', width: 100, value: (r) => r.trades },
  { id: 'last_trade', header: 'Last trade', width: 90, value: (r) => r.last_trade_at && istTime(r.last_trade_at) },
  { id: 'positions', header: 'Opening positions', kind: 'int', width: 130, value: (r) => r.positions },
  { id: 'sources', header: 'Order systems', width: 220, value: (r) => r.sources.join(', ') || null },
]
