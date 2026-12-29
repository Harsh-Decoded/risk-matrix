// The columns of the page Company actions.
import { StatusBadge } from '@/components/app/badges'
import type { GridColumn } from '@/grid/core/gridColumn'
import type { ActionLine, ContractChange } from '@/lib/server/types'
import { capital, segmentName } from '@/lib/words'
import { effectOf, quantityInWords, type Holders } from './rules'

/** Without `holders` nobody knows the present positions. */
const holding = <T,>(count: (r: T, of: Holders) => number | undefined, holders: Holders | null): GridColumn<T> => ({
  id: 'holders',
  header: 'Clients that hold it',
  kind: 'int',
  width: 150,
  summary: 'none',
  value: (r) => holders && (count(r, holders) ?? 0),
  hint: 'Now, over all segments, of the clients that you see.',
})

export const actionsSchema = (holders: Holders | null): GridColumn<ActionLine>[] => [
  { id: 'ex_date', header: 'Ex-date', kind: 'date', width: 110, value: (r) => r.ex_date, hint: 'The first day on which the share trades without it.' },
  { id: 'share', header: 'Share', width: 120, value: (r) => r.symbol },
  {
    id: 'effect',
    header: 'Effect',
    width: 150,
    value: (r) => effectOf(r).name,
    render: (r) => <StatusBadge tone={effectOf(r).tone}>{effectOf(r).name}</StatusBadge>,
  },
  { id: 'taken_as', header: 'Understood as', width: 300, value: (r) => capital(r.taken_as) },
  { id: 'purpose', header: 'In the list of the NSE', width: 420, value: (r) => r.purpose },
  holding((r, of) => of.ofUnderlying.get(r.underlying_id), holders),
]

export const changesSchema = (holders: Holders | null): GridColumn<ContractChange>[] => [
  { id: 'day', header: 'From', kind: 'date', width: 110, value: (r) => r.day, hint: 'The first day with the new terms.' },
  { id: 'segment', header: 'Segment', width: 100, value: (r) => r.segment && segmentName(r.segment) },
  { id: 'contract', header: 'Contract', width: 240, value: (r) => r.contract },
  { id: 'became', header: 'Is now', width: 240, value: (r) => r.became },
  { id: 'quantity', header: 'Quantity', width: 120, value: quantityInWords, hint: 'How many a holder has now for how many before.' },
  {
    id: 'lowered',
    header: 'Lower by',
    kind: 'number',
    width: 110,
    summary: 'none',
    value: (r) => (r.lowered === null ? null : Number(r.lowered)),
    hint: 'What the exchange took off the strike of an option or the price of a future, for a dividend.',
  },
  holding((r, of) => of.ofContract.get(r.became_id), holders),
]
