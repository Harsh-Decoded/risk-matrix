// Bonus shares, splits, rights and dividends, and the futures and options that changed because of them. The server applies
// them by itself when it loads a day; a person looks at what it could not understand.
import { useMemo, useState } from 'react'
import { AlertDescription, AlertTitle } from '@/components/ui/alert'
import { ErrorState } from '@/components/app/states'
import { WarningAlert } from '@/components/app/surfaces'
import { Note } from '@/components/app/text'
import { ToolbarChoice, ToolbarChoiceItem, ToolbarToggle } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import { fmtDate, fmtInt, istToday } from '@/lib/format'
import { useBook } from '@/lib/live/live'
import type { ActionLine, ContractChange } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { TabbedPage } from '@/workspace/TabbedPage'
import { useCompanyActions } from './data'
import { holdersOf, isIn, reachInWords, type Holders, type View } from './rules'
import { actionsSchema, changesSchema } from './schema'

const VIEWS: readonly { value: View; label: string }[] = [
  { value: 'coming', label: 'Today and later' },
  { value: 'past', label: 'Earlier' },
]

export function CompanyActionsPage() {
  const { isKnown, positions } = useBook()
  const holders = useMemo(() => (isKnown ? holdersOf(positions) : null), [isKnown, positions])
  return (
    <TabbedPage
      title="Company actions"
      parts={[
        { value: 'actions', label: 'Actions', content: <ActionsTab holders={holders} /> },
        { value: 'contracts', label: 'Contracts that changed', content: <ChangesTab holders={holders} /> },
      ]}
    />
  )
}

const NO_ACTIONS: ActionLine[] = []
const actionKey = (r: ActionLine) => `${r.ex_date} ${r.symbol} ${r.purpose}`

function ActionsTab({ holders }: { holders: Holders | null }) {
  const q = useCompanyActions()
  const today = istToday()
  const [view, setView] = useState<View>('coming')
  const [changesOnly, setChangesOnly] = useState(false)
  const [heldOnly, setHeldOnly] = useState(false)
  const all = q.data?.actions ?? NO_ACTIONS
  const rows = useMemo(
    () => all.filter((a) => isIn(view, a, today) && (!changesOnly || a.changes_share) && (!heldOnly || holders === null || holders.ofUnderlying.has(a.underlying_id))),
    [all, view, today, changesOnly, heldOnly, holders],
  )
  const schema = useMemo(() => actionsSchema(holders), [holders])
  const reach = q.data && reachInWords(q.data, today)
  return (
    <>
      <PageToolbar>
        <ToolbarChoice aria-label="Show" value={[view]} onValueChange={([wanted]) => wanted && setView(wanted as View)}>
          {VIEWS.map(({ value, label }) => (
            <ToolbarChoiceItem key={value} value={value}>
              {label} {fmtInt(all.filter((a) => isIn(value, a, today)).length)}
            </ToolbarChoiceItem>
          ))}
        </ToolbarChoice>
        <ToolbarToggle pressed={changesOnly} onPressedChange={setChangesOnly}>
          Without dividends
        </ToolbarToggle>
        <ToolbarToggle pressed={heldOnly} onPressedChange={setHeldOnly}>
          Only held by clients
        </ToolbarToggle>
      </PageToolbar>
      <ErrorState error={q.error} what="The company actions are missing" onRetry={() => void q.refetch()} />
      {reach && (
        <WarningAlert>
          <AlertTitle>The list is too old</AlertTitle>
          <AlertDescription>{reach}</AlertDescription>
        </WarningAlert>
      )}
      <div className="min-h-72 flex-1">
        <DataGrid
          gridId="company-actions.actions"
          label="Actions"
          title="Company actions"
          schema={schema}
          data={rows}
          rowKey={actionKey}
          viewKey={`${view} ${changesOnly} ${heldOnly}`}
          loading={!q.data}
          defaultDensity="normal"
          footer={false}
          empty={changesOnly || heldOnly ? 'No action fits these filters' : 'The list has no action for this time'}
        />
      </div>
      <Note>
        {q.data && `From ${fmtDate(q.data.first)} to ${fmtDate(q.data.last)}. `}Quantities and prices change by themselves on the ex-date. What has to be looked at changes nothing until the broker’s file comes.
      </Note>
    </>
  )
}

const NO_CHANGES: ContractChange[] = []
const changeKey = (r: ContractChange) => `${r.day} ${r.contract_id}`

function ChangesTab({ holders }: { holders: Holders | null }) {
  const q = useCompanyActions()
  const [heldOnly, setHeldOnly] = useState(false)
  const all = q.data?.changes ?? NO_CHANGES
  const rows = useMemo(() => all.filter((c) => !heldOnly || holders === null || holders.ofContract.has(c.became_id)).toReversed(), [all, heldOnly, holders])
  const schema = useMemo(() => changesSchema(holders), [holders])
  return (
    <>
      <PageToolbar>
        <ToolbarToggle pressed={heldOnly} onPressedChange={setHeldOnly}>
          Only held by clients
        </ToolbarToggle>
      </PageToolbar>
      <ErrorState error={q.error} what="The contracts that changed are missing" onRetry={() => void q.refetch()} />
      <div className="min-h-72 flex-1">
        <DataGrid
          gridId="company-actions.contracts"
          label="Contracts"
          title="Contracts that changed"
          schema={schema}
          data={rows}
          rowKey={changeKey}
          viewKey={String(heldOnly)}
          loading={!q.data}
          defaultDensity="normal"
          footer={false}
          empty={heldOnly && all.length > 0 ? 'No client holds one of them' : `No contract has changed since ${fmtDate(q.data?.first)}`}
        />
      </div>
      <Note>Found by comparing the contract files of two days. Positions follow by themselves.</Note>
    </>
  )
}
