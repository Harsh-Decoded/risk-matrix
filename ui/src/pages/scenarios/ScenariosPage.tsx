// What positions would gain or lose if the desk's scenarios came true now, and the scenarios themselves.
import { may } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import { DeskLinesTab } from '@/workspace/DeskLinesTab'
import { TabbedPage } from '@/workspace/TabbedPage'
import { AnalysisTab } from './AnalysisTab'
import { scenarioInWords, scenarioKey, scenarioName } from './lines'
import { ScenarioDialog } from './ScenarioDialog'
import { scenariosSchema } from './schema'

export function ScenariosPage() {
  const canChange = may(useUser(), 'limits.write')
  return (
    <TabbedPage
      title="Scenario analysis"
      parts={[
        { value: 'analysis', label: 'Scenario analysis', content: <AnalysisTab /> },
        {
          value: 'scenarios',
          label: 'Scenarios',
          content: (
            <DeskLinesTab
              path="/api/scenarios"
              noun="scenario"
              gridId="scenarios.list"
              title="Scenarios"
              schema={scenariosSchema}
              keyOf={scenarioKey}
              nameOf={scenarioName}
              inWords={scenarioInWords}
              afterwards="Its column goes away for everybody."
              empty="There are no scenarios yet"
              note="Every scenario is a column of the analysis, for everybody. The volatility moves in percent of itself: +20% makes 15% of it 18%."
              canChange={canChange}
              dialog={ScenarioDialog}
            />
          ),
        },
      ]}
    />
  )
}
