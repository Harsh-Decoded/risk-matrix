// What one lot of a contract needs from a client who holds nothing else, bought and sold, at the prices of this moment.
import { useState } from 'react'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import { useDebounced } from '@/hooks/use-debounced'
import { useContractDay } from '@/lib/server/contracts'
import type { LotLine } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useLotMargins } from './data'
import { lotMarginsSchema } from './schema'
import { EVERY, foundInWords, SearchBox, SegmentChoice, type SearchText } from './Search'

const NONE: LotLine[] = []
const contractKey = (r: LotLine) => String(r.id)

export function LotMarginsTab({ text, onText }: SearchText) {
  const [segment, setSegment] = useState(EVERY)
  const words = useDebounced(text.trim(), 250)
  const segments = useContractDay('').data?.segments ?? []
  const q = useLotMargins({ segment: segment === EVERY ? '' : segment, words })
  const { day, found = 0, contracts = NONE } = q.data ?? {}
  return (
    <>
      <PageToolbar>
        <SearchBox text={text} onText={onText} />
        <SegmentChoice value={segment} onChange={setSegment} segments={segments} />
      </PageToolbar>
      <ErrorState error={q.error} what="The margins are missing" onRetry={() => void q.refetch()} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="contracts.lots"
          label="Contracts"
          title="Margin per lot"
          schema={lotMarginsSchema}
          data={contracts}
          rowKey={contractKey}
          viewKey={`${segment} ${words}`}
          loading={!q.data}
          footer={false}
          empty={day === null ? 'No trading day is loaded yet' : 'No contract fits the search'}
        />
      </div>
      <Note>
        {foundInWords(contracts.length, found)}
        The margin of one lot for a client who holds nothing else, in rupees. Other positions can lower it.
      </Note>
    </>
  )
}
