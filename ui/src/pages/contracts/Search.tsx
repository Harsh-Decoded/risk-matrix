// The search box and the choice of a segment, which both parts of the page have.
import { SearchIcon } from 'lucide-react'
import { InputGroup, InputGroupAddon, InputGroupInput } from '@/components/ui/input-group'
import { ToolbarChoice, ToolbarChoiceItem } from '@/components/app/toolbar'
import { fmtInt } from '@/lib/format'
import type { ContractDay } from '@/lib/server/types'
import { segmentName } from '@/lib/words'

export const EVERY = 'every'

export type SearchText = { text: string; onText: (text: string) => void }

export const SearchBox = ({ text, onText }: SearchText) => (
  <InputGroup className="w-80">
    <InputGroupAddon>
      <SearchIcon />
    </InputGroupAddon>
    <InputGroupInput type="search" aria-label="Search contracts" placeholder="NIFTY 29 Dec call 25000, a token or an ISIN" value={text} onChange={(e) => onText(e.target.value)} />
  </InputGroup>
)

export const SegmentChoice = ({ value, onChange, segments }: { value: string; onChange: (segment: string) => void; segments: ContractDay['segments'] }) => (
  <ToolbarChoice aria-label="Segment" value={[value]} onValueChange={([one]) => one && onChange(String(one))}>
    <ToolbarChoiceItem value={EVERY}>Every segment</ToolbarChoiceItem>
    {segments.map((s) => (
      <ToolbarChoiceItem key={s.segment} value={s.segment}>
        {segmentName(s.segment)} {fmtInt(s.contracts)}
      </ToolbarChoiceItem>
    ))}
  </ToolbarChoice>
)

/** Says so when the list has only the first of what was found. */
export const foundInWords = (listed: number, found: number) =>
  found > listed ? `The first ${fmtInt(listed)} of ${fmtInt(found)} contracts are listed. More words narrow the search. ` : ''
