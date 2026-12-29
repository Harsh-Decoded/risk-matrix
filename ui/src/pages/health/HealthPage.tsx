// Health: each program with its state, what needs attention in full sentences, and every check in a table, the worst
// first. When the server stops answering, the last state stays on the screen with its time.
import { useMemo } from 'react'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { ItemContent, ItemDescription, ItemGroup, ItemTitle } from '@/components/ui/item'
import { Skeleton } from '@/components/ui/skeleton'
import { StatusBadge } from '@/components/app/badges'
import { ErrorState } from '@/components/app/states'
import { SeverityItem } from '@/components/app/surfaces'
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import { fmtTime } from '@/lib/format'
import { useHealth } from '@/lib/server/health'
import type { Health, Program } from '@/lib/server/types'
import { checkRows, needsAttention, STATE, type CheckRow } from './rules'
import { checksSchema } from './schema'

const rowKey = (r: CheckRow) => r.key

export function HealthPage() {
  const q = useHealth()
  return (
    <div className="flex h-full min-h-0 flex-col gap-2 p-2">
      <h1 className="sr-only">Health</h1>
      <ErrorState error={q.error} what="The state of the system is missing" onRetry={() => void q.refetch()} />
      {q.data ? <State health={q.data} isOld={q.isError} /> : q.isPending && <Skeleton className="h-80 w-full" />}
    </div>
  )
}

function State({ health, isOld }: { health: Health; isOld: boolean }) {
  const rows = useMemo(() => checkRows(health), [health])
  const urgent = rows.filter(needsAttention)
  return (
    <>
      {isOld && <Note>This was the state at {fmtTime(health.at)}.</Note>}
      <div className="grid shrink-0 grid-cols-[repeat(auto-fit,minmax(16rem,1fr))] gap-2">
        {health.programs.map((program) => (
          <ProgramCard key={program.name} program={program} />
        ))}
      </div>
      <Card size="sm" className="shrink-0">
        <CardHeader>
          <CardTitle>{urgent.length ? 'Needs attention' : 'Nothing needs attention'}</CardTitle>
          <CardDescription>State at {fmtTime(health.at)}. It is asked again every few seconds.</CardDescription>
        </CardHeader>
        {urgent.length > 0 && (
          <CardContent className="max-h-72 overflow-auto">
            <ItemGroup className="gap-0" aria-label="Needs attention">
              {urgent.map((row) => (
                <SeverityItem key={row.key} severity={row.state === 'failed' ? 'critical' : 'warning'} unread size="sm">
                  <ItemContent>
                    <ItemTitle>
                      {row.name}, {row.program}
                    </ItemTitle>
                    <ItemDescription className="line-clamp-none">{row.detail}</ItemDescription>
                  </ItemContent>
                </SeverityItem>
              ))}
            </ItemGroup>
          </CardContent>
        )}
      </Card>
      <div className="min-h-64 flex-1">
        <DataGrid gridId="health" label="Checks" schema={checksSchema} data={rows} rowKey={rowKey} defaultDensity="normal" footer={false} empty="No program has reported a check yet" />
      </div>
    </>
  )
}

function ProgramCard({ program }: { program: Program }) {
  const { word, tone } = STATE[program.state]
  return (
    <Card size="sm">
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          {program.name}
          <StatusBadge tone={tone}>{word}</StatusBadge>
        </CardTitle>
        <CardDescription>
          {program.problem ?? (program.started_at ? `Version ${program.version}, running since ${fmtTime(program.started_at)}` : `Version ${program.version}`)}
        </CardDescription>
      </CardHeader>
    </Card>
  )
}
