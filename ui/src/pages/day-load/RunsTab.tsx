// Every load, closing and clean-up that did something or failed, the newest first.
import { useMemo, useState } from 'react'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { ToolbarToggle } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import type { RunLine } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useRuns } from './data'
import { runsSchema } from './schema'

const NONE: RunLine[] = []
const rowKey = (r: RunLine) => `${r.started_at} ${r.job} ${r.day}`

export function RunsTab() {
  const q = useRuns()
  const [lookOnly, setLookOnly] = useState(false)
  const runs = q.data?.runs ?? NONE
  const rows = useMemo(() => (lookOnly ? runs.filter((r) => r.result !== 'fine') : runs), [runs, lookOnly])
  return (
    <>
      <PageToolbar>
        <ToolbarToggle pressed={lookOnly} onPressedChange={setLookOnly}>
          Only with a problem
        </ToolbarToggle>
      </PageToolbar>
      <ErrorState error={q.error} what="The runs are missing" onRetry={() => void q.refetch()} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="day-load.runs"
          label="Runs"
          schema={runsSchema}
          data={rows}
          rowKey={rowKey}
          viewKey={String(lookOnly)}
          loading={!q.data}
          defaultDensity="normal"
          footer={false}
          empty={lookOnly && runs.length > 0 ? 'Every run went well' : 'Nothing has run yet'}
        />
      </div>
      <Note>The server looks at the folders all the time. A look that finds nothing new is not listed.</Note>
    </>
  )
}
