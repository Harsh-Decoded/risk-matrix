// The days that are over: what every client gained, and the positions behind it.
import { useCallback, useState } from 'react'
import { TabbedPage } from '@/workspace/TabbedPage'
import type { WhichHeld } from './data'
import { HeldTab } from './HeldTab'
import { ALL, ResultsTab } from './ResultsTab'

export function DayHistoryPage() {
  const [tab, setTab] = useState('results')
  const [days, setDays] = useState(ALL)
  const [held, setHeld] = useState<WhichHeld>({ day: '', client: '' })
  const showHeld = useCallback((which: WhichHeld) => {
    setHeld(which)
    setTab('positions')
  }, [])
  return (
    <TabbedPage
      title="Day history"
      tab={tab}
      onTab={setTab}
      parts={[
        { value: 'results', label: 'Results', content: <ResultsTab which={days} onWhich={setDays} onHeld={showHeld} /> },
        { value: 'positions', label: 'Positions at the end of a day', content: <HeldTab which={held} onWhich={setHeld} /> },
      ]}
    />
  )
}
