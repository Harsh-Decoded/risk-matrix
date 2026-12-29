// The lines of limits, one for each client, broker account or everybody, and segment. For each figure the closest line
// that sets it counts. Enter or a double click changes a line.
import { useCallback, useMemo, useState } from 'react'
import { PencilIcon, PlusIcon, Trash2Icon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { ConfirmDialog } from '@/components/app/ConfirmDialog'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import type { RowAction } from '@/grid/types'
import { useClientNames } from '@/lib/server/clients'
import type { ClientName, LimitFields } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useBrokerAccountNames, useLimitChange, useLimits } from './data'
import { LimitDialog } from './LimitDialog'
import type { TabProps } from './RiskControlPage'
import { lineKey, limitsInWords, whomInWords } from './rules'
import { limitsSchema } from './schema'

const NO_LINES: LimitFields[] = []
const NO_NAMES: ClientName[] = []

export function LimitsTab({ canChange }: TabProps) {
  const q = useLimits()
  const clients = useClientNames().data?.clients ?? NO_NAMES
  const accounts = useBrokerAccountNames().data?.accounts ?? NO_NAMES
  const lines = q.data?.lines ?? NO_LINES
  const [editing, setEditing] = useState<{ line: LimitFields | null } | null>(null)
  const [removing, setRemoving] = useState<LimitFields | null>(null)

  const schema = useMemo(() => {
    const names = (list: readonly ClientName[]) => new Map(list.map((c) => [c.code, c.name]))
    const [client, account] = [names(clients), names(accounts)]
    return limitsSchema((line) => client.get(line.client ?? '') ?? account.get(line.broker_account ?? '') ?? null)
  }, [clients, accounts])
  const edit = useCallback((line: LimitFields) => setEditing({ line }), [])
  const rowMenu = useCallback(
    (line: LimitFields): RowAction[] => [
      { label: 'Change limits', icon: PencilIcon, onSelect: () => edit(line) },
      { label: 'Remove line', icon: Trash2Icon, onSelect: () => setRemoving(line), destructive: true },
    ],
    [edit],
  )

  return (
    <>
      <PageToolbar>
        {canChange && (
          <Button variant="ghost" size="sm" onClick={() => setEditing({ line: null })}>
            <PlusIcon data-icon="inline-start" />
            New line
          </Button>
        )}
      </PageToolbar>
      <ErrorState error={q.error} what="The limits are missing" onRetry={() => void q.refetch()} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="risk.limits"
          label="Lines"
          title="Limits"
          schema={schema}
          data={lines}
          rowKey={lineKey}
          loading={q.isPending}
          defaultDensity="normal"
          footer={false}
          onRowClick={canChange ? edit : undefined}
          rowMenu={canChange ? rowMenu : undefined}
          empty="Nobody has a limit yet"
        />
      </div>
      <Note>For each figure the closest line that sets it counts: the client's own, then the broker account's, then that for every client. A new limits list on the server takes the place of all lines.</Note>
      {editing && <LimitDialog line={editing.line} lines={lines} clients={clients} accounts={accounts} onClose={() => setEditing(null)} />}
      {removing && <RemoveLine line={removing} onClose={() => setRemoving(null)} />}
    </>
  )
}

function RemoveLine({ line, onClose }: { line: LimitFields; onClose: () => void }) {
  const remove = useLimitChange(() => {
    toast.push({ tone: 'info', title: `The line for ${whomInWords(line)} is removed` })
    onClose()
  })
  return (
    <ConfirmDialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={`Remove the line for ${whomInWords(line)}?`}
      action="Remove line"
      destructive
      pending={remove.isPending}
      onConfirm={() => remove.mutate({ was: line, now: null })}
    >
      <p>{limitsInWords(line)} A line further away may count instead.</p>
      <ErrorState error={remove.error} what="The line was not removed" className="mt-2" />
    </ConfirmDialog>
  )
}
