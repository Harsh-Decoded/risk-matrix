// The days on which the exchanges are closed, by year.
import { useMemo, useState } from 'react'
import { AlertDescription, AlertTitle } from '@/components/ui/alert'
import { StatusBadge } from '@/components/app/badges'
import { SelectField } from '@/components/app/form'
import { ErrorState } from '@/components/app/states'
import { WarningAlert } from '@/components/app/surfaces'
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import type { GridColumn } from '@/grid/core/gridColumn'
import { istToday } from '@/lib/format'
import type { Holiday } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useCalendar } from './data'
import { CLOSED, fold, nextHoliday, segmentsInWords, weekday, withoutList, yearOf, yearsOf, type HolidayRow } from './rules'

const NONE: Holiday[] = []
const holidayKey = (r: HolidayRow) => r.key

const schema: GridColumn<HolidayRow>[] = [
  { id: 'date', header: 'Date', kind: 'date', width: 110, value: (r) => r.date },
  { id: 'day', header: 'Day', width: 100, value: (r) => weekday(r.date) },
  { id: 'occasion', header: 'Holiday', width: 280, value: (r) => r.occasion },
  {
    id: 'closure',
    header: 'Closed',
    width: 120,
    value: (r) => CLOSED[r.closure],
    render: (r) => <StatusBadge tone={r.closure === 'full' ? 'destructive' : 'warning'}>{CLOSED[r.closure]}</StatusBadge>,
  },
  { id: 'segments', header: 'Segments', width: 460, value: (r) => segmentsInWords(r.segments) },
]

export function CalendarPage() {
  const today = istToday()
  const [year, setYear] = useState(() => yearOf(today))
  const q = useCalendar()
  const holidays = q.data?.holidays ?? NONE
  const all = useMemo(() => fold(holidays), [holidays])
  const rows = useMemo(() => all.filter((r) => yearOf(r.date) === year), [all, year])
  const missing = q.data ? withoutList(holidays, year) : []

  return (
    <div className="flex h-full min-h-0 flex-col gap-2 p-2">
      <h1 className="sr-only">Market calendar</h1>
      <PageToolbar>
        <SelectField size="sm" aria-label="Year" value={year} onValueChange={setYear} options={yearsOf(holidays, today).map((y) => ({ value: y, label: y }))} />
        <Note>{nextHoliday(all, today)}</Note>
      </PageToolbar>
      <ErrorState error={q.error} what="The market calendar is missing" onRetry={() => void q.refetch()} />
      {missing.length > 0 && (
        <WarningAlert>
          <AlertTitle>
            No holiday list of {year}: {segmentsInWords(missing)}
          </AlertTitle>
          <AlertDescription>Until the list is loaded, every weekday of the year counts as a trading day there.</AlertDescription>
        </WarningAlert>
      )}
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="calendar"
          label="Holidays"
          title="Market calendar"
          schema={schema}
          data={rows}
          rowKey={holidayKey}
          viewKey={year}
          loading={!q.data}
          defaultDensity="normal"
          footer={false}
          empty={`No holiday of ${year} is known`}
        />
      </div>
      <Note>Saturdays and Sundays are closed too. The lists come from the exchanges.</Note>
    </div>
  )
}
