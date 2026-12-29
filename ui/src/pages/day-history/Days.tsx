// The days that a table is about: how they are picked, what they brought together, and what they are without.
import { useMemo, type ReactNode } from 'react'
import { XIcon } from 'lucide-react'
import { AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { WarningAlert } from '@/components/app/surfaces'
import { InlineStat } from '@/components/app/text'
import { fmtInt, istToday } from '@/lib/format'
import { resultIn } from '@/lib/money'
import type { DayResult } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { ClientPick } from './ClientPick'
import { ALL, type WhichDays } from './data'
import { gapsInWords, totalsOf } from './rules'

type Picked = {
  which: WhichDays
  onWhich: (which: WhichDays) => void
  /** the days that the server took, which stand in the boxes until somebody picks others */
  shown: { first: string | null; last: string | null } | undefined
  children?: ReactNode
}

export function DaysToolbar({ which, onWhich, shown, children }: Picked) {
  const first = which.first || (shown?.first ?? '')
  const last = which.last || (shown?.last ?? '')
  const isPicked = Object.values(which).some(Boolean)
  // an emptied date is one that is still being typed
  const setDay = (end: 'first' | 'last') => (day: string) => day && onWhich({ ...which, first, last, [end]: day })
  return (
    <PageToolbar>
      <Label htmlFor="history-first">From</Label>
      <Input id="history-first" type="date" className="w-36" value={first} max={last || istToday()} onChange={(e) => setDay('first')(e.target.value)} />
      <Label htmlFor="history-last">Until</Label>
      <Input id="history-last" type="date" className="w-36" value={last} min={first || undefined} max={istToday()} onChange={(e) => setDay('last')(e.target.value)} />
      <ClientPick value={which.client} onPick={(client) => onWhich({ ...which, client })} />
      {children}
      {isPicked && (
        <Button variant="ghost" size="sm" onClick={() => onWhich(ALL)}>
          <XIcon data-icon="inline-start" />
          Clear
        </Button>
      )}
    </PageToolbar>
  )
}

export function DaysSummary({ days }: { days: readonly DayResult[] }) {
  const totals = useMemo(() => totalsOf(days), [days])
  const gaps = useMemo(() => gapsInWords(days), [days])
  return (
    <>
      {totals.closed > 0 && (
        <div className="flex flex-wrap gap-x-4 gap-y-1">
          <InlineStat label="Closed days">{fmtInt(totals.closed)}</InlineStat>
          <InlineStat label="MTM of these days">₹ {resultIn('rupee', totals.mtm)}</InlineStat>
        </div>
      )}
      {gaps !== null && (
        <WarningAlert>
          <AlertTitle>Not every day is complete</AlertTitle>
          <AlertDescription>{gaps}</AlertDescription>
        </WarningAlert>
      )}
    </>
  )
}
