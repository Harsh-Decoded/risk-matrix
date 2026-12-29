// The columns of the three tables of the ban period.
import { StatusBadge, type Tone } from '@/components/app/badges'
import type { GridColumn } from '@/grid/core/gridColumn'
import { ROWS_TABLE, type SheetBody } from '@/grid/core/sheet'
import type { BanHolder, NearBan } from '@/lib/server/types'
import { doubtOf, stateOf, STATES, type BanRow, type BanState, type OwnBan } from './rules'

export const LARGEST_FIRST: Partial<SheetBody> = { tables: { [ROWS_TABLE]: { sorting: [{ id: 'value', desc: true }] } } }

const TONES: Record<BanState, Tone> = { over: 'destructive', held: 'warning', free: 'neutral' }

const futures = (id: 'allowed' | 'now' | 'over', header: string): GridColumn<BanRow> => ({ id, header, kind: 'number', decimals: 1, width: 110, value: (r) => r.holder?.[id] ?? null })
const amount = (id: 'value' | 'penalty', header: string): GridColumn<BanRow> => ({
  id,
  header,
  kind: 'number',
  decimals: 0,
  money: true,
  width: 130,
  value: ({ holder }) => rupees(holder, id),
})
const rupees = (holder: BanHolder | null, id: 'value' | 'penalty') => (holder === null || holder[id] === null ? null : Number(holder[id]))

export const bannedSchema: GridColumn<BanRow>[] = [
  { id: 'stock', header: 'Stock', width: 130, value: (r) => r.symbol },
  { id: 'by', header: 'Banned by', width: 100, value: (r) => (r.isOwn ? 'The desk' : 'NSE') },
  { id: 'client', header: 'Client', width: 100, value: (r) => r.holder?.who ?? null },
  { id: 'name', header: 'Name', width: 180, value: (r) => r.holder?.name ?? null },
  { id: 'state', header: 'State', width: 130, value: (r) => STATES[stateOf(r)], render: (r) => <StatusBadge tone={TONES[stateOf(r)]}>{STATES[stateOf(r)]}</StatusBadge> },
  futures('allowed', 'Allowed'),
  futures('now', 'Now'),
  futures('over', 'Too much'),
  amount('value', 'Value of too much'),
  amount('penalty', 'Likely penalty'),
  { id: 'doubt', header: 'About the figures', width: 280, value: (r) => doubtOf(r.holder) },
]

export const nearSchema: GridColumn<NearBan>[] = [
  { id: 'stock', header: 'Stock', width: 160, value: (r) => r.symbol },
  { id: 'share', header: 'Percent of the market-wide limit', kind: 'number', decimals: 2, width: 230, value: (r) => r.share },
]

export const ownSchema: GridColumn<OwnBan>[] = [
  { id: 'stock', header: 'Stock', width: 160, value: (r) => r.symbol },
  { id: 'state', header: 'State', width: 150, value: (r) => (r.holders === null ? 'Counts in a moment' : 'Banned') },
  { id: 'holders', header: 'Clients with positions', kind: 'number', decimals: 0, width: 170, value: (r) => r.holders },
]
