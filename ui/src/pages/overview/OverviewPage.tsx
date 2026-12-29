// The start page: how the book stands now, what may be wrong with the figures, the month so far, and the clients to look
// at first.
import { useMemo, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader } from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { SelectField } from '@/components/app/form'
import { EmptyState } from '@/components/app/states'
import { fmtInt, fmtShort } from '@/lib/format'
import { useBook } from '@/lib/live/live'
import type { ClientRow } from '@/lib/live/rows'
import { mtmBySegment } from '@/lib/live/sums'
import { usePref } from '@/lib/prefs'
import { useWaitingAlerts } from '@/lib/server/alerts'
import { may } from '@/lib/server/api'
import { useHealth } from '@/lib/server/health'
import { useUser } from '@/lib/server/session'
import { cn } from '@/lib/utils'
import { PageToolbar } from '@/workspace/PageToolbar'
import { workspace } from '@/workspace/controller'
import { ClientsCard } from './ClientsCard'
import { isMoneyUnit, MONEY_UNITS, sizeIn, type MoneyUnit } from '@/lib/money'
import { MonthCard } from './MonthCard'
import { Notices } from './Notices'
import { Result } from './Result'
import { fundsInWords, largestLosses, missingNow, mostUsed, noticesOf, totalsOf } from './rules'
import { SegmentCard } from './SegmentCard'

export function OverviewPage() {
  const book = useBook()
  const { data: health } = useHealth(may(useUser(), 'health.read'))
  const [unit, setUnit] = usePref<MoneyUnit>('overview.money', 'rupee', isMoneyUnit)
  const { clients } = book
  const totals = useMemo(() => totalsOf(clients), [clients])
  const shares = useMemo(() => mtmBySegment(book.positions), [book.positions])
  const missing = useMemo(() => missingNow(book), [book])
  const notices = useMemo(() => noticesOf(book, health), [book, health])
  const nobody = book.isKnown && totals.clients === 0

  return (
    <div className="h-full overflow-y-auto">
      <h1 className="sr-only">Overview</h1>
      <PageToolbar>
        <SelectField size="sm" aria-label="Unit of the amounts" value={unit} onValueChange={(v) => isMoneyUnit(v) && setUnit(v)} options={MONEY_UNITS} />
      </PageToolbar>
      <div className="mx-auto flex w-full max-w-7xl flex-col gap-2 p-2">
        <Notices notices={notices} />
        {!book.isKnown && <Loading />}
        {nobody && <EmptyState title="Nobody has positions" hint="Figures appear here with the first trades of the day." />}
        {book.isKnown && !nobody && (
          <>
            <div className="grid grid-cols-2 gap-2 xl:grid-cols-4">
              <Figure name="MTM today" note={`${fmtInt(totals.clients)} clients have positions`}>
                <Result value={totals.mtm} unit={unit} />
              </Figure>
              <Figure name="MTM this month" note="Counted from the opening file">
                <Result value={totals.month} unit={unit} />
              </Figure>
              <Figure name="Margin" note={fundsInWords(totals)} isBad={totals.short > 0}>
                {totals.margin === null ? <span className="text-base text-muted-foreground">Not known</span> : <span className="font-mono">{sizeIn(unit, totals.margin)}</span>}
              </Figure>
              <AlertsFigure />
            </div>
            <div className="grid items-start gap-2 lg:grid-cols-3">
              <MonthCard day={book.day} mtm={totals.mtm} month={totals.month} missing={missing} unit={unit} />
              <SegmentCard shares={shares} unit={unit} />
            </div>
            <div className="grid items-start gap-2 lg:grid-cols-2">
              <ClientsCard
                title="Largest losses today"
                description="By the MTM of the day."
                clients={largestLosses(clients)}
                figure={(c) => <Result value={c.dayMtm} unit={unit} />}
                empty="Nobody has a loss today."
              />
              <ClientsCard title="Highest margin used" description="In percent of the funds." clients={mostUsed(clients)} figure={usedOf} empty="Nobody uses any margin." />
            </div>
          </>
        )}
      </div>
    </div>
  )
}

const usedOf = ({ used }: ClientRow) => <span className={cn('font-mono', (used === null || used > 100) && 'text-destructive')}>{used === null ? 'No funds' : `${fmtShort(used)} %`}</span>

function Figure({ name, note, isBad = false, children }: { name: string; note: ReactNode; isBad?: boolean; children: ReactNode }) {
  return (
    <Card size="sm">
      <CardHeader>
        <CardDescription>{name}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-1">
        <span className="text-lg/tight font-medium sm:text-2xl/tight">{children}</span>
        <span className={cn('text-xs', isBad ? 'text-destructive' : 'text-muted-foreground')}>{note}</span>
      </CardContent>
    </Card>
  )
}

function AlertsFigure() {
  const { waiting } = useWaitingAlerts()
  const open = (
    <Button variant="link" size="sm" className="h-auto p-0 text-xs" onClick={() => workspace.open('/alerts')}>
      Open Alerts
    </Button>
  )
  return (
    <Figure name="Alerts to review" note={open}>
      {!waiting ? (
        <span className="text-base text-muted-foreground">Not known</span>
      ) : (
        <>
          <span className="font-mono">{fmtInt(waiting.breaches + waiting.warnings)}</span>
          {waiting.breaches > 0 && (
            <span className="ml-2 text-xs font-normal text-destructive">
              {fmtInt(waiting.breaches)} {waiting.breaches === 1 ? 'breach' : 'breaches'}
            </span>
          )}
        </>
      )}
    </Figure>
  )
}

const Loading = () => (
  <div className="grid gap-2 lg:grid-cols-3" aria-busy="true" aria-label="Loading">
    <Skeleton className="h-24 lg:col-span-3" />
    <Skeleton className="h-72 lg:col-span-2" />
    <Skeleton className="h-72" />
  </div>
)
