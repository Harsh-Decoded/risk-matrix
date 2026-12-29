// The days on which the exchanges are closed, by year.
import { useMemo, useState } from 'react'
import { AlertDescription, AlertTitle } from '@/components/ui/alert'
import { SelectField } from '@/components/app/form'
import { ErrorState } from '@/components/app/states'
import { WarningAlert } from '@/components/app/surfaces'
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import { istToday } from '@/lib/format'
import type { Holiday } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useCalendar } from './data'
import { fold, nextHoliday, segmentsInWords, withoutList, yearOf, yearsOf, type HolidayRow } from './rules'
import { holidaysSchema } from './schema'

const NONE: Holiday[] = []
const holidayKey = (r: HolidayRow) => r.key

export function HolidaysTab() {
  const today = istToday()
  const [year, setYear] = useState(() => yearOf(today))
  const q = useCalendar()
  const holidays = q.data?.holidays ?? NONE
  const all = useMemo(() => fold(holidays), [holidays])
  const rows = useMemo(() => all.filter((r) => yearOf(r.date) === year), [all, year])
  const missing = q.data ? withoutList(holidays, year) : []

  return (
    <>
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
          schema={holidaysSchema}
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
    </>
  )
}
