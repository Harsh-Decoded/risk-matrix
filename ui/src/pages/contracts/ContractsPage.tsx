// What the exchanges trade: a search in the contracts of any loaded day, with lot sizes and the last closing prices.
import { useState } from 'react'
import { SearchIcon } from 'lucide-react'
import { InputGroup, InputGroupAddon, InputGroupInput } from '@/components/ui/input-group'
import { SelectField } from '@/components/app/form'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { ToolbarChoice, ToolbarChoiceItem } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import { useDebounced } from '@/hooks/use-debounced'
import { fmtDate, fmtInt } from '@/lib/format'
import type { ContractLine } from '@/lib/server/types'
import { segmentName } from '@/lib/words'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useContractDay, useContracts } from './data'
import { contractsSchema } from './schema'

const NONE: ContractLine[] = []
const EVERY = 'every'
const contractKey = (r: ContractLine) => String(r.id)

export function ContractsPage() {
  const [picked, setPicked] = useState('')
  const [wanted, setWanted] = useState(EVERY)
  const [text, setText] = useState('')
  const words = useDebounced(text.trim(), 250)
  const loaded = useContractDay(picked)
  const { days = [], day: present = null, segments = [] } = loaded.data ?? {}
  const day = picked || (present ?? '')
  // a segment that is not loaded for another day is not picked there
  const segment = segments.some((s) => s.segment === wanted) ? wanted : EVERY
  const q = useContracts({ day, segment: segment === EVERY ? '' : segment, words })
  const { found = 0, contracts = NONE } = q.data ?? {}
  const hasNoDay = loaded.data !== undefined && day === ''

  return (
    <div className="flex h-full min-h-0 flex-col gap-2 p-2">
      <h1 className="sr-only">Contracts</h1>
      <PageToolbar>
        <InputGroup className="w-80">
          <InputGroupAddon>
            <SearchIcon />
          </InputGroupAddon>
          <InputGroupInput type="search" aria-label="Search contracts" placeholder="NIFTY 29 Dec call 25000, a token or an ISIN" value={text} onChange={(e) => setText(e.target.value)} />
        </InputGroup>
        <SelectField size="sm" aria-label="Trading day" placeholder="No day is loaded" value={day} onValueChange={setPicked} options={days.map((d) => ({ value: d, label: fmtDate(d) }))} />
        <ToolbarChoice aria-label="Segment" value={[segment]} onValueChange={([one]) => one && setWanted(String(one))}>
          <ToolbarChoiceItem value={EVERY}>Every segment</ToolbarChoiceItem>
          {segments.map((s) => (
            <ToolbarChoiceItem key={s.segment} value={s.segment}>
              {segmentName(s.segment)} {fmtInt(s.contracts)}
            </ToolbarChoiceItem>
          ))}
        </ToolbarChoice>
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
          empty={hasNoDay ? 'No trading day is loaded yet' : 'No contract fits the search'}
        />
      </div>
      <Note>
        {found > contracts.length && `The first ${fmtInt(contracts.length)} of ${fmtInt(found)} contracts are listed. More words narrow the search. `}
        Closing prices and open interest are those of the trading day before.
      </Note>
    </div>
  )
}
