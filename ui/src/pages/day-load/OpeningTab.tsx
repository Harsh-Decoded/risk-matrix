// What opened a day: the broker's file, and where our own closing positions of the day before say something else.
import { useMemo, useState } from 'react'
import { BookOpenIcon } from 'lucide-react'
import { AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Spinner } from '@/components/ui/spinner'
import { ConfirmDialog } from '@/components/app/ConfirmDialog'
import { SelectField } from '@/components/app/form'
import { ErrorState } from '@/components/app/states'
import { WarningAlert } from '@/components/app/surfaces'
import { InlineStat, Note } from '@/components/app/text'
import { RefreshButton, ToolbarToggle } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import { fmtClock, fmtDate, fmtInt } from '@/lib/format'
import type { OpeningCheck, OpeningDifference } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useDayLoad, useOpenFromOwn, useOpening } from './data'
import { isUnderWay, openingInWords, requestInWords, segmentsInWords } from './rules'
import { differencesSchema } from './schema'

const NONE: OpeningDifference[] = []
const rowKey = (r: OpeningDifference) => `${r.client} ${r.contract_id}`

export function OpeningTab({ canLoad }: { canLoad: boolean }) {
  const [picked, setPicked] = useState('')
  const [withoutCosts, setWithoutCosts] = useState(false)
  const [isAsking, setAsking] = useState(false)
  const loaded = useDayLoad(picked)
  const { days = [], standing = null, request = null } = loaded.data ?? {}
  const day = picked || (loaded.data?.day ?? '')
  // what stands here while another day is on its way is of the day before
  const isOfDay = loaded.data?.day === day
  const q = useOpening(isOfDay ? day : '', standing?.since ?? null, request)
  const open = useOpenFromOwn(() => setAsking(false))
  const check = isOfDay ? q.data : undefined
  const differences = check?.differences ?? NONE
  const rows = useMemo(() => (withoutCosts ? differences.filter((d) => d.kind !== 'cost') : differences), [differences, withoutCosts])
  const isBusy = open.isPending || isUnderWay(request)
  const about = check && openingInWords(check)
  return (
    <>
      <PageToolbar>
        <SelectField size="sm" aria-label="Trading day" value={day} onValueChange={setPicked} options={days.map((d) => ({ value: d, label: fmtDate(d) }))} />
        <ToolbarToggle pressed={withoutCosts} onPressedChange={setWithoutCosts}>
          Without other costs
        </ToolbarToggle>
        <RefreshButton onRefresh={() => void q.refetch()} busy={q.isFetching} />
        {canLoad && check?.can_open_from_own && (
          <Button variant="ghost" size="sm" disabled={isBusy} focusableWhenDisabled onClick={() => setAsking(true)}>
            {isBusy ? <Spinner data-icon="inline-start" /> : <BookOpenIcon data-icon="inline-start" />}
            Open from our own positions
          </Button>
        )}
      </PageToolbar>
      <ErrorState error={loaded.error} what="The state of the day is missing" onRetry={() => void loaded.refetch()} />
      <ErrorState error={q.error} what="The opening positions were not compared" onRetry={() => void q.refetch()} />
      {request?.wish === 'open_from_own' && <Note>{requestInWords(request)}</Note>}
      {about && (
        <WarningAlert>
          <AlertTitle>{check.opened_by === 'broker' ? 'Not compared' : 'Without the broker’s file'}</AlertTitle>
          <AlertDescription>{about}</AlertDescription>
        </WarningAlert>
      )}
      {check && check.compared !== null && <Compared check={check} compared={check.compared} />}
      <div className="min-h-72 flex-1">
        <DataGrid
          gridId="day-load.opening"
          label="Differences"
          title="Differences between the broker’s opening file and our own positions"
          schema={differencesSchema}
          data={rows}
          rowKey={rowKey}
          viewKey={`${day} ${withoutCosts}`}
          loading={!check && !q.error && !loaded.error}
          defaultDensity="normal"
          footer={false}
          empty={emptyInWords(check, differences.length)}
        />
      </div>
      <Note>
        {check && check.compared !== null && `Compared at ${fmtClock(q.dataUpdatedAt)}. `}A company’s shares are compared as one, over both exchanges. A difference changes nothing: the broker’s file opens the day.
        {check && check.left_out > 0 && ' The page Trades lists the lines that were left out, in its part for order systems.'}
      </Note>
      {isAsking && (
        <ConfirmDialog
          open
          onOpenChange={(isOpen) => !isOpen && setAsking(false)}
          title={`Open ${fmtDate(day)} from our own positions?`}
          action="Open the day"
          destructive
          pending={open.isPending}
          onConfirm={() => open.mutate(day)}
        >
          <p>The positions at the close of {segmentsInWords(check?.closed ?? [])} become the opening positions of the day. A transfer or a correction that only the broker knows is then missing in positions, MTM and margins.</p>
          <p className="mt-2">The broker’s file takes their place as soon as it comes.</p>
          <ErrorState error={open.error} what="The day was not opened" className="mt-2" />
        </ConfirmDialog>
      )}
    </>
  )
}

function emptyInWords(check: OpeningCheck | undefined, differences: number): string {
  if (!check) return 'The differences are not known'
  if (check.compared === null) return 'Nothing was compared'
  return differences > 0 ? 'Only costs are different' : 'Every position that was compared is the same'
}

function Compared({ check: { closed, not_closed, left_out, differences }, compared }: { check: OpeningCheck; compared: number }) {
  return (
    <div className="flex flex-wrap gap-x-4 gap-y-1">
      <InlineStat label="Compared">{fmtInt(compared)}</InlineStat>
      <InlineStat label="Not the same" tone={differences.length > 0 ? 'destructive' : undefined}>
        {fmtInt(differences.length)}
      </InlineStat>
      <InlineStat label="Our own positions">{segmentsInWords(closed)}</InlineStat>
      {not_closed.length > 0 && (
        <InlineStat label="Not closed, and not compared" tone="warning">
          {segmentsInWords(not_closed)}
        </InlineStat>
      )}
      {left_out > 0 && (
        <InlineStat label="Lines left out, and not compared" tone="warning" title="Nobody knows the client or the contract of these lines.">
          {fmtInt(left_out)}
        </InlineStat>
      )}
    </div>
  )
}
