// The desk's own rules: a figure, when it is worth an alert, and for whom.
import { DeskLinesTab } from '@/workspace/DeskLinesTab'
import { RuleDialog } from './RuleDialog'
import { ruleInWords, ruleKey, ruleName } from './ruleLines'
import { rulesSchema } from './schema'

export function RulesTab({ canChange }: { canChange: boolean }) {
  return (
    <DeskLinesTab
      path="/api/rules"
      noun="rule"
      gridId="risk.rules"
      title="Rules"
      schema={rulesSchema}
      keyOf={ruleKey}
      nameOf={ruleName}
      inWords={ruleInWords}
      afterwards="Its open alerts end."
      empty="The desk has no rules of its own yet"
      note="Figures are rounded to two places before they are compared. A new list of rules on the server takes the place of all of them, and a rule that keeps its name keeps its alerts."
      canChange={canChange}
      dialog={RuleDialog}
    />
  )
}
