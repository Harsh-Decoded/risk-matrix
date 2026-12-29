// The trades of the day, and for the desk how far the files of the order systems are read.
import { may } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import { TabbedPage } from '@/workspace/TabbedPage'
import { SystemsTab } from './SystemsTab'
import { TradesTab } from './TradesTab'

const TRADES = { value: 'trades', label: 'Trades', content: <TradesTab /> }
const SYSTEMS = { value: 'systems', label: 'Order systems', content: <SystemsTab /> }

export function TradesPage() {
  const seesSystems = may(useUser(), 'positions.read.all')
  return <TabbedPage title="Trades" parts={seesSystems ? [TRADES, SYSTEMS] : [TRADES]} />
}
