// Market watch: the prices of contracts that the user picked, whether a client holds them or not, in lists of their own.
import { useCallback, useMemo, useState } from 'react'
import { ChevronDownIcon, PencilIcon, PlusIcon, Trash2Icon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { DropdownMenu, DropdownMenuContent, DropdownMenuGroup, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { ConfirmDialog } from '@/components/app/ConfirmDialog'
import { SelectField } from '@/components/app/form'
import { ErrorState } from '@/components/app/states'
import { DataGrid } from '@/grid/DataGrid'
import type { RowAction } from '@/grid/types'
import { fmtInt } from '@/lib/format'
import { newList, toggled, useWatchLists, withoutContract } from '@/lib/watchLists'
import { PageToolbar } from '@/workspace/PageToolbar'
import { AddContracts } from './AddContracts'
import { useQuotes } from './data'
import { NameDialog } from './NameDialog'
import { rowsOf, type WatchRow } from './rules'
import { watchSchema } from './schema'

const rowKey = (r: WatchRow) => String(r.id)
type Open = 'add' | 'new' | 'rename' | 'delete' | null

export function MarketWatchPage() {
  const { lists, isKnown, isPending, error, retry, add, change, remove } = useWatchLists()
  const [picked, setPicked] = useState('')
  const [open, setOpen] = useState<Open>(null)
  const close = () => setOpen(null)
  // nobody has to make a list before the first contract
  const fresh = useMemo(() => newList(lists), [lists])
  const list = lists.find((l) => l.key === picked) ?? lists[0] ?? fresh
  const hasList = lists.includes(list)
  const ids = useMemo(() => list.contracts.map((c) => c.id), [list])
  const q = useQuotes(ids)
  const isAnswer = q.data !== undefined && !q.isPlaceholderData
  const rows = useMemo(() => rowsOf(list.contracts, q.data?.quotes ?? [], isAnswer), [list, q.data, isAnswer])
  const names = lists.map((l) => l.name)

  const rowMenu = useCallback((r: WatchRow): RowAction[] => [{ label: `Remove from ${list.name}`, icon: Trash2Icon, onSelect: () => void change(list, (now) => withoutContract(now, r.id)) }], [list, change])

  return (
    <div className="flex h-full min-h-0 flex-col gap-2 p-2">
      <h1 className="sr-only">Market watch</h1>
      <PageToolbar>
        {lists.length > 1 && <SelectField size="sm" aria-label="List" value={list.key} onValueChange={setPicked} options={lists.map((l) => ({ value: l.key, label: `${l.name}, ${fmtInt(l.contracts.length)}` }))} />}
        <Button size="sm" onClick={() => setOpen('add')} disabled={!isKnown}>
          <PlusIcon data-icon="inline-start" />
          Add contracts
        </Button>
        <DropdownMenu>
          <DropdownMenuTrigger render={<Button variant="outline" size="sm" disabled={!isKnown} />}>
            Lists
            <ChevronDownIcon data-icon="inline-end" />
          </DropdownMenuTrigger>
          <DropdownMenuContent>
            <DropdownMenuGroup>
              <DropdownMenuItem onClick={() => setOpen('new')}>
                <PlusIcon />
                New list
              </DropdownMenuItem>
              <DropdownMenuItem disabled={!hasList} onClick={() => setOpen('rename')}>
                <PencilIcon />
                Rename {list.name}
              </DropdownMenuItem>
              <DropdownMenuItem variant="destructive" disabled={!hasList} onClick={() => setOpen('delete')}>
                <Trash2Icon />
                Delete {list.name}
              </DropdownMenuItem>
            </DropdownMenuGroup>
          </DropdownMenuContent>
        </DropdownMenu>
      </PageToolbar>
      <ErrorState error={error} what="Your lists are missing" onRetry={retry} />
      <ErrorState error={q.error} what={q.data ? 'No new prices arrive, and those below are old' : 'The prices do not arrive'} onRetry={() => void q.refetch()} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="market-watch"
          title="Market watch"
          label="Contracts"
          schema={watchSchema}
          data={rows}
          rowKey={rowKey}
          viewKey={list.key}
          loading={isPending}
          footer={false}
          rowMenu={rowMenu}
          empty={isKnown ? `${list.name} is empty. Add contracts puts some in.` : 'Your lists are not known'}
        />
      </div>
      {open === 'add' && <AddContracts list={list} onToggle={(contract) => void change(list, (now) => toggled(now, contract))} onClose={close} />}
      {open === 'new' && (
        <NameDialog
          title="New list"
          name=""
          taken={names}
          onSave={(name) => {
            void add({ ...fresh, name })
            setPicked(fresh.key)
          }}
          onClose={close}
        />
      )}
      {open === 'rename' && <NameDialog title={`Rename ${list.name}`} name={list.name} taken={names} onSave={(name) => void change(list, (now) => ({ ...now, name }))} onClose={close} />}
      <ConfirmDialog
        open={open === 'delete'}
        onOpenChange={(isOpen) => !isOpen && close()}
        title={`Delete ${list.name}?`}
        action="Delete"
        destructive
        onConfirm={() => {
          void remove(list)
          close()
        }}
      >
        {list.contracts.length === 0 ? 'The list is empty.' : `The list has ${fmtInt(list.contracts.length)} ${list.contracts.length === 1 ? 'contract' : 'contracts'}. It cannot be brought back.`}
      </ConfirmDialog>
    </div>
  )
}
