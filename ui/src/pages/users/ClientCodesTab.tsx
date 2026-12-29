// The clients that a trader sees; nothing of any other client reaches the browser. The box above the list searches codes
// and names; tick, untick or paste a list. A ticked code that no client has is kept and marked, because the client may
// still come. Nothing changes before Save, which replaces the whole list. The list is one stop of the Tab key: the arrows,
// Home and End move in it and Space ticks.
import { useMemo, useRef, useState } from 'react'
import { ClipboardPasteIcon, SearchIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { Field, FieldError, FieldGroup, FieldLabel } from '@/components/ui/field'
import { InputGroup, InputGroupAddon, InputGroupInput } from '@/components/ui/input-group'
import { ScrollArea } from '@/components/ui/scroll-area'
import { Spinner } from '@/components/ui/spinner'
import { Switch } from '@/components/ui/switch'
import { StatusBadge } from '@/components/app/badges'
import { EmptyState, ErrorState, LoadingRows } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { useRovingList } from '@/hooks/use-roving-list'
import { fmtInt } from '@/lib/format'
import type { UserLine } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { useClientNames } from '@/lib/server/clients'
import { changeUser, useClientsOfUser, useUsersChange } from './data'
import { PasteCodesDialog } from './PasteCodesDialog'
import { codeLines, inCodes, MAX_CODES, sameCodes, unknownCodes, type CodeLine } from './rules'

/** Lines drawn at once; the search narrows a long list. */
const SHOWN = 300
const CODE_BOX = '[role="checkbox"]'
const LIST_ID = 'user-codes-list'

/** A button that is off after its work hands the focus to the list, or to the search when the list is empty. */
const focusList = () =>
  (document.querySelector<HTMLElement>(`#${LIST_ID} [data-roving-current]`) ?? document.getElementById('user-codes-find'))?.focus()

export function ClientCodesTab({ user }: { user: UserLine }) {
  const saved = useClientsOfUser(user.id)
  const names = useClientNames()
  const savedCodes = useMemo(() => (saved.data?.clients ?? []).map((c) => c.code), [saved.data])
  /** null: as saved */
  const [draft, setDraft] = useState<ReadonlySet<string> | null>(null)
  const ticked = useMemo(() => draft ?? new Set(savedCodes), [draft, savedCodes])
  const [find, setFind] = useState('')
  const [tickedOnly, setTickedOnly] = useState(false)
  const [pasting, setPasting] = useState(false)
  const clients = useMemo(() => names.data?.clients ?? [], [names.data])
  const { lines, matches } = useMemo(() => codeLines(clients, ticked, find, tickedOnly, SHOWN), [clients, ticked, find, tickedOnly])
  const unknown = useMemo(() => unknownCodes(ticked, clients).length, [ticked, clients])

  const change = (fn: (s: Set<string>) => void) =>
    setDraft((prev) => {
      const s = new Set(prev ?? savedCodes)
      fn(s)
      return s
    })
  const save = useUsersChange(
    (codes: string[]) => changeUser(user, { clients: codes }),
    (_, codes) => {
      setDraft(null)
      toast.push({ tone: 'info', title: `The clients of ${user.username} are saved`, body: `${inCodes(codes.length)}. The screens of the user follow at once.` })
    },
  )
  const changed = draft !== null && !sameCodes(draft, savedCodes)
  const tooMany = ticked.size > MAX_CODES
  const tickShown = (on: boolean) => {
    change((s) => lines.forEach((l) => (on ? s.add(l.code) : s.delete(l.code))))
    focusList()
  }
  const saveCodes = () => {
    save.mutate([...ticked].sort())
    focusList()
  }
  const undo = () => {
    setDraft(null)
    focusList()
  }

  if (saved.isPending || names.isPending) return <LoadingRows rows={6} />
  if (saved.isError) return <ErrorState error={saved.error} what="The clients of this user are missing" onRetry={() => void saved.refetch()} />

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <ErrorState error={names.error} what="The client list is missing, so only the ticked codes are shown" onRetry={() => void names.refetch()} />
      <FieldGroup className="gap-3">
        <Field>
          <FieldLabel htmlFor="user-codes-find">Find a client</FieldLabel>
          <InputGroup>
            <InputGroupAddon>
              <SearchIcon />
            </InputGroupAddon>
            <InputGroupInput id="user-codes-find" type="search" placeholder="Code or name" autoComplete="off" value={find} onChange={(e) => setFind(e.target.value)} />
          </InputGroup>
        </Field>
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
          <Field orientation="horizontal" className="w-auto">
            <Switch id="user-codes-ticked" checked={tickedOnly} onCheckedChange={setTickedOnly} />
            <FieldLabel htmlFor="user-codes-ticked">Show ticked only</FieldLabel>
          </Field>
          <Button variant="outline" size="sm" onClick={() => setPasting(true)}>
            <ClipboardPasteIcon data-icon="inline-start" />
            Paste a list
          </Button>
          <Button variant="ghost" size="sm" disabled={!lines.some((l) => !l.ticked)} onClick={() => tickShown(true)}>
            Tick the {fmtInt(lines.length)} shown
          </Button>
          <Button variant="ghost" size="sm" disabled={!lines.some((l) => l.ticked)} onClick={() => tickShown(false)}>
            Untick the {fmtInt(lines.length)} shown
          </Button>
        </div>
      </FieldGroup>
      <ScrollArea className="min-h-0 flex-1">
        {lines.length ? (
          <CodeList lines={lines} onTick={(code, on) => change((s) => (on ? s.add(code) : s.delete(code)))} />
        ) : (
          <EmptyState title={find || tickedOnly ? 'No client matches' : 'The client list is empty'} hint={tickedOnly && !ticked.size ? 'No code is ticked yet.' : undefined} />
        )}
      </ScrollArea>
      <Note>
        {inCodes(ticked.size)} ticked{unknown ? `, ${fmtInt(unknown)} not in the client list` : ''}.
        {matches > lines.length ? ` Showing ${fmtInt(lines.length)} of ${fmtInt(matches)}: search to see the others.` : ''}
      </Note>
      {tooMany && <FieldError>At most {fmtInt(MAX_CODES)} clients for one user. For more, choose another role.</FieldError>}
      <ErrorState error={save.error} what="The clients were not saved" />
      <div className="flex gap-2">
        <Button disabled={!changed || tooMany || save.isPending} onClick={saveCodes}>
          {save.isPending && <Spinner data-icon="inline-start" />}
          Save
        </Button>
        <Button variant="outline" disabled={!changed || save.isPending} onClick={undo}>
          Undo changes
        </Button>
      </div>
      {pasting && <PasteCodesDialog clients={clients} onAdd={(codes) => change((s) => codes.forEach((c) => s.add(c)))} onClose={() => setPasting(false)} />}
    </div>
  )
}

function CodeList({ lines, onTick }: { lines: CodeLine[]; onTick: (code: string, on: boolean) => void }) {
  const ref = useRef<HTMLDivElement>(null)
  const onKey = useRovingList(ref, CODE_BOX)
  return (
    <FieldGroup ref={ref} id={LIST_ID} onKeyDownCapture={onKey} data-slot="checkbox-group" className="p-2" role="group" aria-label="Client codes">
      {lines.map((l) => (
        <Field key={l.code} orientation="horizontal">
          <Checkbox id={`user-code-${l.code}`} checked={l.ticked} onCheckedChange={(on) => onTick(l.code, on)} />
          <FieldLabel htmlFor={`user-code-${l.code}`}>
            <span className="font-mono">{l.code}</span>
            {l.name && <span className="text-muted-foreground">{l.name}</span>}
            {l.name === null && <StatusBadge tone="warning">Not in the client list</StatusBadge>}
          </FieldLabel>
        </Field>
      ))}
    </FieldGroup>
  )
}
