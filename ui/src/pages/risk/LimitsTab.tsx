// The lines of limits, one for each client, broker account or everybody, and segment. For each figure the closest line
// that sets it counts.
import { useMemo } from 'react'
import { DeskLinesTab } from '@/workspace/DeskLinesTab'
import { useNameOf } from '@/workspace/whomColumns'
import { LimitDialog } from './LimitDialog'
import { limitsInWords, lineKey, lineName } from './rules'
import { limitsSchema } from './schema'

export function LimitsTab({ canChange }: { canChange: boolean }) {
  const nameOf = useNameOf()
  return (
    <DeskLinesTab
      path="/api/limits"
      noun="line"
      gridId="risk.limits"
      title="Limits"
      schema={useMemo(() => limitsSchema(nameOf), [nameOf])}
      keyOf={lineKey}
      nameOf={lineName}
      inWords={limitsInWords}
      afterwards="A line further away may count instead."
      empty="Nobody has a limit yet"
      note="For each figure the closest line that sets it counts: the client's own, then the broker account's, then that for every client. A new limits list on the server takes the place of all lines."
      canChange={canChange}
      dialog={LimitDialog}
    />
  )
}
