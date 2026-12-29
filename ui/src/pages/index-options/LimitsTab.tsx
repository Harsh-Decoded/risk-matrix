// The desk's own limits on index options. They can only be below those of the exchanges.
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
      path="/api/index-limits"
      noun="line"
      gridId="index-options.limits"
      title="Limits on index options"
      schema={useMemo(() => limitsSchema(nameOf), [nameOf])}
      keyOf={lineKey}
      nameOf={lineName}
      inWords={limitsInWords}
      afterwards="A line further away may count instead, and otherwise the limits of the exchanges."
      empty="Only the limits of the exchanges count"
      note="For each figure the closest line that sets it counts: the client's own, then the broker account's, then that for every client, and otherwise the limits of the exchanges. A new list on the server takes the place of all lines."
      canChange={canChange}
      dialog={LimitDialog}
    />
  )
}
