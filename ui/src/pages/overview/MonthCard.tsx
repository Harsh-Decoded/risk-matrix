// The month so far: today, the whole month, and the MTM of every trading day as a chart or a table.
import { useState } from 'react'
import { ChartColumnIcon, TableIcon } from 'lucide-react'
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { Toggle } from '@/components/ui/toggle'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { fmtDate } from '@/lib/format'
import { useMonthResults } from './data'
import { MonthChart } from './MonthChart'
import { resultIn, type MoneyUnit } from '@/lib/money'
import { Result } from './Result'
import { barsOf, type Bar } from './rules'

/** `missing` says what today's figure is without. */
type Props = { day: string; mtm: number; month: number; missing: string | null; unit: MoneyUnit }

export function MonthCard({ day, mtm, month, missing, unit }: Props) {
  const [isTable, setIsTable] = useState(false)
  const q = useMonthResults(day)
  const bars = q.data ? barsOf(q.data.days, day, mtm, missing) : null
  return (
    <Card className="lg:col-span-2">
      <CardHeader>
        <CardTitle>MTM of the month</CardTitle>
        <CardDescription>Each trading day, and the total as a line. Today moves with the prices.</CardDescription>
        <CardAction>
          <Toggle size="sm" variant="outline" aria-label="Show the month as a table" pressed={isTable} onPressedChange={setIsTable}>
            {isTable ? <ChartColumnIcon /> : <TableIcon />}
          </Toggle>
        </CardAction>
      </CardHeader>
      <CardContent className="flex flex-col gap-2">
        <ErrorState error={q.error} what="The days that are over are missing" onRetry={() => void q.refetch()} />
        {bars ? isTable ? <MonthTable bars={bars} unit={unit} /> : <MonthChart bars={bars} unit={unit} /> : q.isPending && <Skeleton className="h-48 w-full" />}
        {bars && <About bars={bars} month={month} unit={unit} />}
      </CardContent>
    </Card>
  )
}

/** What the figures leave out, when they do. */
function About({ bars, month, unit }: { bars: readonly Bar[]; month: number; unit: MoneyUnit }) {
  const total = bars.at(-1)?.running ?? 0
  const lines = [
    ...(bars.some((b) => b.missing) ? ['* The figure of this day is not complete.'] : []),
    ...(Math.abs(month - total) >= 1 ? [`The days add up to ${resultIn(unit, total)}. The MTM this month, ${resultIn(unit, month)}, counts from the opening file.`] : []),
  ]
  return lines.map((line) => (
    <Note key={line} className="text-xs">
      {line}
    </Note>
  ))
}

function MonthTable({ bars, unit }: { bars: readonly Bar[]; unit: MoneyUnit }) {
  return (
    <Table>
      <TableHeader>
        <TableRow>
          <TableHead>Day</TableHead>
          <TableHead className="text-right">MTM</TableHead>
          <TableHead className="text-right">Total</TableHead>
          <TableHead>What is missing</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {bars.map((bar) => (
          <TableRow key={bar.day}>
            <TableCell>
              {fmtDate(bar.day)}
              {bar.isToday && ', now'}
            </TableCell>
            <TableCell className="text-right">{bar.mtm !== null && <Result value={bar.mtm} unit={unit} />}</TableCell>
            <TableCell className="text-right">
              <Result value={bar.running} unit={unit} />
            </TableCell>
            <TableCell className="whitespace-normal text-muted-foreground">{bar.missing}</TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  )
}
