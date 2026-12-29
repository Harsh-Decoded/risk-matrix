// A position by what it is: calls, puts, futures or shares. Under a level they say what an underlying or a client holds
// of each.
import type { GridColumn } from '@/grid/core/gridColumn'
import type { Instrument, PositionRow } from '@/lib/live/rows'

type Column = GridColumn<PositionRow>
type Is = (i: Instrument) => boolean

const isCall: Is = (i) => i.kind === 'option' && i.side === 'CE'
const isPut: Is = (i) => i.kind === 'option' && i.side !== 'CE'

const net = (id: string, header: string, is: Is): Column => ({ id, header, kind: 'int', width: 100, value: (r) => (r.instrument && is(r.instrument) ? r.net : null) })
const mtm = (id: string, header: string, is: Is): Column => ({
  id,
  header,
  kind: 'number',
  decimals: 0,
  money: true,
  colour: 'pnl',
  width: 110,
  value: (r) => (r.instrument && is(r.instrument) ? r.dayMtm : null),
})

/** Currency pairs such as EURUSD cost dollars or yen. */
const isInRupees = ({ segment, underlying }: Instrument) => segment !== 'NSECD' || underlying.symbol.endsWith('INR')

/** What the delta is worth in the underlying, in rupees. */
export function deltaValue({ instrument, delta }: PositionRow): number | null {
  if (!instrument || delta === null || instrument.underlying.price === null || !isInRupees(instrument)) return null
  return delta * instrument.underlying.price
}

export const splitColumns: Column[] = [
  net('net_calls', 'Net calls', isCall),
  net('net_puts', 'Net puts', isPut),
  net('net_futures', 'Net futures', (i) => i.kind === 'future'),
  net('net_shares', 'Net shares', (i) => i.kind === 'share'),
  mtm('options_mtm', 'Options MTM', (i) => i.kind === 'option'),
  mtm('futures_mtm', 'Futures MTM', (i) => i.kind === 'future'),
  mtm('shares_mtm', 'Shares MTM', (i) => i.kind === 'share'),
  { id: 'delta_value', header: 'Delta value', kind: 'number', decimals: 0, money: true, width: 125, value: deltaValue, hint: 'Delta times the price of the underlying: what the same shares would be worth.' },
  {
    id: 'no_greeks',
    header: 'Without Greeks',
    kind: 'int',
    width: 116,
    value: ({ instrument, net: open, delta }) => (instrument?.kind === 'option' && open !== 0 ? Number(delta === null) : null),
    hint: 'Open options whose Greeks are not known. The sums of the Greeks are without them.',
  },
  {
    id: 'clients',
    header: 'Clients',
    kind: 'int',
    width: 80,
    entity: true,
    value: () => 1,
    finer: { part: (r) => String(r.instrument?.underlying.id ?? ''), value: () => 1 },
    ownValue: () => null,
    hint: 'How many clients have a position there.',
  },
]
