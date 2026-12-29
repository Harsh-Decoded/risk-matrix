// The highest margin of every client on a day, and the margins at the moments when it was kept, against the funds of that
// day. Enter opens the client.
import { useCallback, useMemo, useState } from 'react'
import { SelectField } from '@/components/app/form'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { ToolbarChoice, ToolbarChoiceItem, ToolbarToggle } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import { clientWindow } from '@/lib/clientWindow'
import { fmtDate } from '@/lib/format'
import type { KeptLine, KeptMoment } from '@/lib/server/types'
import { SEGMENTS } from '@/lib/server/words.gen'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useKeptMargins } from './data'
import { LARGEST_PEAK_FIRST, peaksSchema } from './schema'

const NOBODY: KeptLine[] = []
const NO_MOMENTS: KeptMoment[] = []
const TOGETHER = 'together'
const rowKey = (r: KeptLine) => r.who

export function PeaksTab() {
  const [picked, setPicked] = useState('')
  const [segment, setSegment] = useState(TOGETHER)
  const [shortOnly, setShortOnly] = useState(false)
  const isTogether = segment === TOGETHER
  const q = useKeptMargins({ day: picked, segment: isTogether ? '' : segment })
  const { days = [], day: present = null, clients = NOBODY, moments = NO_MOMENTS } = q.data ?? {}
  const day = picked || (present ?? '')
  const isFiltered = shortOnly && isTogether
  const rows = useMemo(() => (isFiltered ? clients.filter((c) => c.shortfall !== null) : clients), [clients, isFiltered])
  const schema = useMemo(() => peaksSchema(moments, isTogether), [moments, isTogether])
  const open = useCallback((r: KeptLine) => (r.is_account ? undefined : clientWindow.open(r.who)), [])
  return (
    <>
      <PageToolbar>
        <SelectField size="sm" aria-label="Trading day" placeholder="No day is loaded" value={day} onValueChange={setPicked} options={days.map((d) => ({ value: d, label: fmtDate(d) }))} />
        <ToolbarChoice aria-label="Segment" value={[segment]} onValueChange={([one]) => one && setSegment(String(one))}>
          <ToolbarChoiceItem value={TOGETHER}>All segments together</ToolbarChoiceItem>
          {SEGMENTS.map(({ code, name }) => (
            <ToolbarChoiceItem key={code} value={code}>
              {name}
            </ToolbarChoiceItem>
          ))}
        </ToolbarChoice>
        {isTogether && (
          <ToolbarToggle pressed={shortOnly} onPressedChange={setShortOnly}>
            Only not covered
          </ToolbarToggle>
        )}
      </PageToolbar>
      <ErrorState error={q.error} what="The kept margins are missing" onRetry={() => void q.refetch()} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="margins.peaks"
          label="Clients"
          title="Peak margins"
          schema={schema}
          data={rows}
          rowKey={rowKey}
          viewKey={`${day} ${segment} ${isFiltered}`}
          loading={!q.data}
          builtIn={LARGEST_PEAK_FIRST}
          onRowClick={open}
          empty={present === null && q.data ? 'No trading day is loaded yet' : isFiltered && clients.length > 0 ? 'The funds cover every peak' : 'No margin was kept on this day'}
        />
      </div>
      <Note>
        The clearing corporations look at the margins at moments that nobody knows before. Here they are kept at moments at random and at each close. Peaks follow the first margin file of the day.
      </Note>
    </>
  )
}
