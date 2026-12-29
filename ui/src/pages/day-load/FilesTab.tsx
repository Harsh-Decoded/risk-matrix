// How a day stands: its segments, every file that belongs to it, and a button to load it now.
import { useMemo, useState } from 'react'
import { DownloadIcon, TriangleAlertIcon } from 'lucide-react'
import { AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Spinner } from '@/components/ui/spinner'
import { ConfirmDialog } from '@/components/app/ConfirmDialog'
import { SelectField } from '@/components/app/form'
import { ErrorState } from '@/components/app/states'
import { WarningAlert } from '@/components/app/surfaces'
import { InlineStat, Note } from '@/components/app/text'
import { ToolbarToggle } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import { fmtClock, fmtDate, istDate } from '@/lib/format'
import type { DayFile, DayStanding } from '@/lib/server/types'
import { capital, segmentName } from '@/lib/words'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useDayLoad, useLoad } from './data'
import { isOpen, isUnderWay, requestInWords, SEGMENT_STATE } from './rules'
import { filesSchema } from './schema'

const NO_FILES: DayFile[] = []
const rowKey = (r: DayFile) => `${r.what} ${r.file_name}`

export function FilesTab({ canLoad }: { canLoad: boolean }) {
  const [picked, setPicked] = useState('')
  const [openOnly, setOpenOnly] = useState(false)
  const [isAsking, setAsking] = useState(false)
  const q = useDayLoad(picked)
  const load = useLoad(() => setAsking(false))
  const { days = [], day = '', standing = null, request = null } = q.data ?? {}
  const files = standing?.files ?? NO_FILES
  const rows = useMemo(() => (openOnly ? files.filter(isOpen) : files), [files, openOnly])
  const refused = files.filter((f) => f.outcome === 'refused')
  const isBusy = load.isPending || isUnderWay(request)
  const mayLoad = canLoad && q.data?.can_load === true
  return (
    <>
      <PageToolbar>
        <SelectField size="sm" aria-label="Trading day" value={picked || day} onValueChange={setPicked} options={days.map((d) => ({ value: d, label: fmtDate(d) }))} />
        <ToolbarToggle pressed={openOnly} onPressedChange={setOpenOnly}>
          Only not loaded
        </ToolbarToggle>
        {mayLoad && (
          <Button variant="ghost" size="sm" disabled={isBusy} focusableWhenDisabled onClick={() => load.mutate({ day, is_doubtful: false })}>
            {isBusy ? <Spinner data-icon="inline-start" /> : <DownloadIcon data-icon="inline-start" />}
            Load now
          </Button>
        )}
        {mayLoad && refused.length > 0 && (
          <Button variant="ghost" size="sm" disabled={isBusy} focusableWhenDisabled onClick={() => setAsking(true)}>
            <TriangleAlertIcon data-icon="inline-start" />
            Take refused files
          </Button>
        )}
      </PageToolbar>
      <ErrorState error={q.error} what="The state of the day is missing" onRetry={() => void q.refetch()} />
      {!isAsking && <ErrorState error={load.error} what="The day is not being loaded" />}
      {request && <Note>{requestInWords(request)}</Note>}
      {standing && <Standing standing={standing} />}
      <div className="min-h-72 flex-1">
        <DataGrid
          gridId="day-load.files"
          label="Files"
          title="Files of a day"
          schema={filesSchema}
          data={rows}
          rowKey={rowKey}
          viewKey={`${day} ${openOnly}`}
          loading={!q.data}
          defaultDensity="normal"
          footer={false}
          empty={openOnly && files.length > 0 ? 'Every file is loaded' : 'Nothing is loaded for this day yet'}
        />
      </div>
      <Note>
        {standing && `The last change was on ${fmtDate(istDate(standing.since))} at ${fmtClock(standing.since)}. `}
        New files are loaded by themselves within a minute, for today and for the next trading day.
        {standing && standing.unused.length > 0 && ` Files in the folder that were not used: ${standing.unused.join(', ')}.`}
      </Note>
      {isAsking && (
        <ConfirmDialog
          open
          onOpenChange={(open) => !open && setAsking(false)}
          title={`Take the refused files of ${fmtDate(day)}?`}
          action="Take them"
          destructive
          pending={load.isPending}
          onConfirm={() => load.mutate({ day, is_doubtful: true })}
        >
          <p>They were refused, because they look wrong. What they lack is then missing from the figures of the day. A file that cannot be read at all stays refused.</p>
          <ul className="mt-2 list-disc pl-4">
            {refused.map((f) => (
              <li key={rowKey(f)}>
                {f.what}: {f.notes.join('; ')}
              </li>
            ))}
          </ul>
          <ErrorState error={load.error} what="The files were not taken" className="mt-2" />
        </ConfirmDialog>
      )}
    </>
  )
}

function Standing({ standing: { segments, missing, warnings } }: { standing: DayStanding }) {
  return (
    <>
      <Lines title="This day still misses" lines={missing} />
      <Lines title="Worth a look" lines={warnings} />
      <div className="flex flex-wrap gap-x-4 gap-y-1">
        {segments.map(({ segment, state, notes }) => {
          const { name, tone } = SEGMENT_STATE[state]
          return (
            <InlineStat key={segment} label={segmentName(segment)} title={notes.join('; ') || undefined} tone={tone === 'destructive' || tone === 'warning' ? tone : undefined}>
              {state === 'closed' && notes.length > 0 ? `${name}, ${notes.join(', ')}` : name}
            </InlineStat>
          )
        })}
      </div>
    </>
  )
}

function Lines({ title, lines }: { title: string; lines: readonly string[] }) {
  if (lines.length === 0) return null
  return (
    <WarningAlert>
      <AlertTitle>{title}</AlertTitle>
      <AlertDescription>{capital(lines.join('; '))}.</AlertDescription>
    </WarningAlert>
  )
}
