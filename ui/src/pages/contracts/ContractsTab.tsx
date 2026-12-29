// A search in the contracts of any loaded day, with lot sizes and the last closing prices.
import { useCallback, useState } from 'react'
import { EyeIcon } from 'lucide-react'
import { SelectField } from '@/components/app/form'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import type { RowAction } from '@/grid/types'
import { useDebounced } from '@/hooks/use-debounced'
import { fmtDate } from '@/lib/format'
import { useContractDay, useContracts } from '@/lib/server/contracts'
import type { ContractLine } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { holds, isFull, newList, useWatchLists, withContract } from '@/lib/watchLists'
import { PageToolbar } from '@/workspace/PageToolbar'
import { EVERY, foundInWords, SearchBox, SegmentChoice, type SearchText } from './Search'
import { contractsSchema } from './schema'

const NONE: ContractLine[] = []
const contractKey = (r: ContractLine) => String(r.id)

export function ContractsTab({ text, onText }: SearchText) {
  const [picked, setPicked] = useState('')
  const [wanted, setWanted] = useState(EVERY)
  const words = useDebounced(text.trim(), 250)
  const loaded = useContractDay(picked)
  const { days = [], day: present = null, segments = [] } = loaded.data ?? {}
  const day = picked || (present ?? '')
  // a segment that is not loaded for another day is not picked there
  const segment = segments.some((s) => s.segment === wanted) ? wanted : EVERY
  const q = useContracts({ day, segment: segment === EVERY ? '' : segment, words })
  const { found = 0, contracts = NONE } = q.data ?? {}
  const hasNoDay = loaded.data !== undefined && day === ''
  const { lists, isKnown, change } = useWatchLists()
  const rowMenu = useCallback(
    ({ id, contract: name, segment }: ContractLine): RowAction[] =>
      (!isKnown ? [] : lists.length > 0 ? lists : [newList(lists)])
        .filter((list) => !holds(list, id) && !isFull(list))
        .map((list) => ({
          label: `Watch in ${list.name}`,
          icon: EyeIcon,
          onSelect: async () => {
            if (await change(list, (now) => withContract(now, { id, name, segment }))) toast.push({ tone: 'info', title: `${name} is in ${list.name}`, href: '/market-watch' })
          },
        })),
    [lists, isKnown, change],
  )

  return (
    <>
      <PageToolbar>
        <SearchBox text={text} onText={onText} />
        <SelectField size="sm" aria-label="Trading day" placeholder="No day is loaded" value={day} onValueChange={setPicked} options={days.map((d) => ({ value: d, label: fmtDate(d) }))} />
        <SegmentChoice value={segment} onChange={setWanted} segments={segments} />
      </PageToolbar>
      <ErrorState error={loaded.error} what="The loaded days are missing" onRetry={() => void loaded.refetch()} />
      <ErrorState error={q.error} what="The contracts are missing" onRetry={() => void q.refetch()} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="contracts"
          label="Contracts"
          schema={contractsSchema}
          data={contracts}
          rowKey={contractKey}
          viewKey={`${day} ${segment} ${words}`}
          loading={!q.data && !hasNoDay}
          footer={false}
          rowMenu={rowMenu}
          empty={hasNoDay ? 'No trading day is loaded yet' : 'No contract fits the search'}
        />
      </div>
      <Note>
        {foundInWords(contracts.length, found)}
        Closing prices and open interest are those of the trading day before.
      </Note>
    </>
  )
}
