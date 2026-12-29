// Every position in every scenario, as tables of clients and their underlyings, and the worst case of each.
import { useMemo, useState } from 'react'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { ToolbarChoice, ToolbarChoiceItem, ToolbarToggle } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import { clientWindow } from '@/lib/clientWindow'
import { fmtClock, fmtInt } from '@/lib/format'
import type { DeskLine } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useScenarioGains } from './data'
import { scenarioRows, type Basis, type Choice, type ScenarioRow } from './rules'
import { analysisSchema, byClient } from './schema'

const NO_SCENARIOS: DeskLine[] = []
const rowKey = (r: ScenarioRow) => r.key
const entityKey = (r: ScenarioRow) => r.client.code
const openClient = (r: ScenarioRow) => clientWindow.open(r.client.code)

export function AnalysisTab() {
  const q = useScenarioGains()
  const [choice, setChoice] = useState<Choice>({ basis: 'after', withoutExpiring: false })
  const rows = useMemo(() => (q.data ? scenarioRows(q.data.book.positions, q.data.gains, choice) : []), [q.data, choice])
  // every answer brings the scenarios again, mostly the same ones
  const scenarios = JSON.stringify(q.data?.gains.scenarios ?? NO_SCENARIOS)
  const schema = useMemo(() => analysisSchema(JSON.parse(scenarios) as DeskLine[]), [scenarios])
  const unknown = useMemo(() => rows.filter((r) => r.isUnknown).length, [rows])

  return (
    <>
      <PageToolbar>
        <ToolbarChoice value={[choice.basis]} onValueChange={([picked]) => setChoice((now) => ({ ...now, basis: (picked as Basis | undefined) ?? now.basis }))} aria-label="What the scenarios show">
          <ToolbarChoiceItem value="after" title="The MTM of the day once the scenario has come true">
            MTM after the move
          </ToolbarChoiceItem>
          <ToolbarChoiceItem value="move" title="Only what the scenario itself brings">
            Only the move
          </ToolbarChoiceItem>
        </ToolbarChoice>
        <ToolbarToggle pressed={choice.withoutExpiring} onPressedChange={(withoutExpiring) => setChoice((now) => ({ ...now, withoutExpiring }))}>
          Without today’s expiries
        </ToolbarToggle>
      </PageToolbar>
      <ErrorState error={q.error} what="The scenarios cannot be calculated" onRetry={() => void q.refetch()} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="scenarios.analysis"
          title="Scenario analysis"
          label="Positions"
          schema={schema}
          data={rows}
          rowKey={rowKey}
          entityKey={entityKey}
          builtIn={byClient}
          viewKey={JSON.stringify(choice)}
          loading={!q.data}
          onRowClick={openClient}
          empty="Nobody has positions"
        />
      </div>
      <Note>
        All prices and volatilities move at once from where they are now, and no time passes. Options are calculated again, everything else moves with its price.
        {q.data && ` Renewed every 5 seconds, last at ${fmtClock(q.data.book.at)}.`}
        {unknown > 0 && ` ${fmtInt(unknown)} ${unknown === 1 ? 'position is' : 'positions are'} in no sum, because a price, a volatility or a currency rate is missing.`}
      </Note>
    </>
  )
}
