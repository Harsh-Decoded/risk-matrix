// The audit log: who signed in, and who changed what, newest first and by day. The filters above the page are asked of the
// server. Enter or a double click opens an entry with the change field by field. A line under the table loads older ones.
import { useMemo, useState } from 'react'
import { XIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Separator } from '@/components/ui/separator'
import { Spinner } from '@/components/ui/spinner'
import { ComboField } from '@/components/app/form'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { RefreshButton } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import { fmtInt, istToday } from '@/lib/format'
import type { AuditEntry } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useAuditChoices, useAuditEntries, type AuditFilter } from './data'
import { EntrySheet } from './EntrySheet'
import { auditLook, auditSchema } from './schema'

const NONE: AuditFilter = { user: '', action: '', from: '', to: '' }

export function AuditPage() {
  const [filter, setFilter] = useState<AuditFilter>(NONE)
  const [open, setOpen] = useState<AuditEntry | null>(null)
  const q = useAuditEntries(filter)
  const choices = useAuditChoices()
  const entries = useMemo(() => q.data?.pages.flatMap((page) => page.entries) ?? [], [q.data])
  const users = useMemo(() => (choices.data?.users ?? []).map((u) => ({ value: u, label: u })), [choices.data])
  const actions = useMemo(() => (choices.data?.actions ?? []).map((a) => ({ value: a.code, label: a.name })), [choices.data])
  const today = istToday()
  const set = (key: keyof AuditFilter) => (value: string) => setFilter((f) => ({ ...f, [key]: value }))
  const isFiltered = Object.values(filter).some(Boolean)

  return (
    <div className="flex h-full min-h-0 flex-col gap-2 p-2">
      <h1 className="sr-only">Audit log</h1>
      <PageToolbar>
        <RefreshButton onRefresh={() => void q.refetch()} busy={q.isRefetching} />
        <Separator orientation="vertical" />
        <ComboField value={filter.user} options={users} onValueChange={set('user')} placeholder="Any user" aria-label="User" />
        <ComboField value={filter.action} options={actions} onValueChange={set('action')} placeholder="Any action" aria-label="Action" />
        <Label htmlFor="audit-from">From</Label>
        <Input id="audit-from" type="date" className="w-36" value={filter.from} max={filter.to || today} onChange={(e) => set('from')(e.target.value)} />
        <Label htmlFor="audit-until">Until</Label>
        <Input id="audit-until" type="date" className="w-36" value={filter.to} min={filter.from || undefined} max={today} onChange={(e) => set('to')(e.target.value)} />
        {isFiltered && (
          <Button variant="ghost" size="sm" onClick={() => setFilter(NONE)}>
            <XIcon data-icon="inline-start" />
            Clear filters
          </Button>
        )}
      </PageToolbar>
      <ErrorState error={choices.error} what="The lists of users and actions are missing" onRetry={() => void choices.refetch()} />
      <ErrorState error={q.error} what="The audit log is missing" onRetry={() => void q.refetch()} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="audit"
          label="Entries"
          title="Audit log"
          schema={auditSchema}
          data={entries}
          rowKey={(r) => String(r.id)}
          viewKey={JSON.stringify(filter)}
          loading={q.isPending}
          defaultDensity="normal"
          builtIn={auditLook}
          footer={false}
          onRowClick={setOpen}
          empty={isFiltered ? 'No entry fits these filters' : 'No entries yet'}
        />
      </div>
      {q.hasNextPage && (
        <div className="flex items-center gap-2">
          <Note>The newest {fmtInt(entries.length)} entries are shown.</Note>
          {/* aria-disabled and not disabled: the focus stays on the button while older entries load */}
          <Button variant="outline" size="sm" aria-disabled={q.isFetchingNextPage || undefined} onClick={() => !q.isFetchingNextPage && void q.fetchNextPage()}>
            {q.isFetchingNextPage && <Spinner data-icon="inline-start" />}
            Load older entries
          </Button>
        </div>
      )}
      <EntrySheet entry={open} onClose={() => setOpen(null)} />
    </div>
  )
}
