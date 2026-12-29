// The search for contracts to watch. Enter puts one in the list or takes it out again, and the window stays open for more.
import { useState } from 'react'
import { Command, CommandDialog, CommandEmpty, CommandInput, CommandItem, CommandList } from '@/components/ui/command'
import { ErrorState } from '@/components/app/states'
import { useDebounced } from '@/hooks/use-debounced'
import { fmtInt } from '@/lib/format'
import { useContractDay, useContracts } from '@/lib/server/contracts'
import { segmentName } from '@/lib/words'
import { holds, isFull, WATCHED_AT_MOST, type Watched, type WatchList } from '@/lib/watchLists'

/** More than these nobody reads: one more word is faster. */
const SHOWN = 50

type Props = { list: WatchList; onToggle: (contract: Watched) => void; onClose: () => void }

export function AddContracts({ list, onToggle, onClose }: Props) {
  const [text, setText] = useState('')
  const words = useDebounced(text.trim(), 250)
  const loaded = useContractDay('')
  const q = useContracts({ day: words === '' ? '' : (loaded.data?.day ?? ''), segment: '', words })
  // Enter must not reach what an earlier text has found
  const isAnswer = text.trim() === words && !q.isPlaceholderData
  const found = words !== '' && isAnswer ? (q.data?.contracts ?? []) : []
  const isFullNow = isFull(list)
  const nothing =
    text.trim() === '' ? 'Type a symbol, an expiry, a strike or a token.' : loaded.data?.day === null ? 'No trading day is loaded yet.' : isAnswer && q.data ? 'No contract fits the search.' : 'Searching…'

  return (
    <CommandDialog open onOpenChange={(open) => !open && onClose()} title={`Contracts of ${list.name}`} description="Enter puts a contract in the list or takes it out again.">
      <Command shouldFilter={false}>
        <CommandInput placeholder="NIFTY 29 Dec call 25000" value={text} onValueChange={setText} />
        {/* a fixed height, so that the window stands still while the search runs */}
        <CommandList className="h-72">
          {!q.error && !loaded.error && <CommandEmpty>{nothing}</CommandEmpty>}
          {found.slice(0, SHOWN).map(({ id, contract, segment }) => {
            const isIn = holds(list, id)
            return (
              <CommandItem
                key={id}
                value={String(id)}
                data-checked={isIn}
                disabled={isFullNow && !isIn}
                onSelect={() => onToggle({ id, name: contract, segment })}
              >
                {contract}
                <span className="text-muted-foreground">{segmentName(segment)}</span>
                {isIn && <span className="sr-only">, in the list</span>}
              </CommandItem>
            )
          })}
        </CommandList>
        <ErrorState error={loaded.error ?? q.error} what="The contracts are missing" onRetry={() => void (loaded.error ? loaded : q).refetch()} />
        <p className="px-3 py-2 text-muted-foreground" role="status">
          {isFullNow ? `The list is full: it holds ${WATCHED_AT_MOST} contracts at most.` : `${fmtInt(list.contracts.length)} of ${WATCHED_AT_MOST} contracts are in the list.`}
          {found.length > SHOWN && ` The search found more than ${SHOWN}; more words narrow it.`}
        </p>
      </Command>
    </CommandDialog>
  )
}
