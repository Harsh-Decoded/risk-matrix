// A whole list from a file, as the server takes it from its own folder. First the dialog says what the list would change,
// and only then it can be loaded.
import { useState } from 'react'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Field, FieldDescription, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { FormDialog } from '@/components/app/FormDialog'
import { ErrorState, LoadingRows } from '@/components/app/states'
import { WarningAlert } from '@/components/app/surfaces'
import { fmtInt } from '@/lib/format'
import type { ListResult } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { useListLoad, useListTrial, type ListName } from './data'
import { changesOf, codesInWords, refusedInWords, textOf } from './rules'

const FORM = 'client-list'
const LISTS: Record<ListName, { title: string; columns: string }> = {
  clients: { title: 'Load a client list', columns: 'code, name, status, pan, broker_account, trade_ids' },
  'broker-accounts': { title: 'Load a list of broker accounts', columns: 'code, name, pan, cross_margin' },
}

export function ListDialog({ list, onClose }: { list: ListName; onClose: () => void }) {
  const [text, setText] = useState<string | null>(null)
  const trial = useListTrial(list)
  const load = useListLoad(list, (result) => {
    toast.push({ tone: 'info', title: `${fmtInt(result.new.length)} new, ${fmtInt(result.changed.length)} changed`, body: 'The list is loaded.' })
    onClose()
  })
  const read = async (file: File | undefined) => {
    trial.reset()
    load.reset()
    setText(null)
    if (!file) return
    const text = textOf(await file.arrayBuffer())
    setText(text)
    trial.mutate(text)
  }
  const result = trial.data
  const isLoadable = result !== undefined && !result.problems.length && changesOf(result) > 0

  return (
    <FormDialog
      id={FORM}
      className="sm:max-w-lg"
      title={LISTS[list].title}
      description="Lines of the file are added or take the place of those with the same code. What the file does not name stays as it is."
      save={load}
      failed="The list was not loaded"
      action="Load"
      isReady={isLoadable}
      onSubmit={() => text !== null && load.mutate(text)}
      onClose={onClose}
    >
      <Field>
        <FieldLabel htmlFor={`${FORM}-file`}>File</FieldLabel>
        <Input id={`${FORM}-file`} type="file" accept=".csv,text/csv" autoFocus onChange={(e) => void read(e.target.files?.[0])} aria-describedby={`${FORM}-columns`} />
        <FieldDescription id={`${FORM}-columns`}>A CSV file whose first line names the columns: {LISTS[list].columns}</FieldDescription>
      </Field>
      <ErrorState error={trial.error} what="The file cannot be read" />
      {trial.isPending && <LoadingRows rows={3} />}
      {result && <Outcome result={result} />}
    </FormDialog>
  )
}

function Outcome({ result }: { result: ListResult }) {
  const { refused, problems } = result
  const changes = [
    codesInWords(result.new, 'new'),
    codesInWords(result.changed, 'changed'),
    `${fmtInt(result.unchanged)} as they are already`,
    `${fmtInt(result.not_listed)} not in the file`,
  ]
  return (
    <div className="grid gap-4" aria-live="polite">
      <Alert>
        <AlertTitle>{changesOf(result) ? 'The file would change this' : 'The file changes nothing'}</AlertTitle>
        <Lines of={changes} />
      </Alert>
      {refused.length > 0 && (
        <WarningAlert>
          <AlertTitle>Some lines are left out</AlertTitle>
          <Lines of={refused.map(refusedInWords)} />
        </WarningAlert>
      )}
      {problems.length > 0 && (
        <Alert variant="destructive">
          <AlertTitle>The list cannot be loaded</AlertTitle>
          <Lines of={problems} />
        </Alert>
      )}
    </div>
  )
}

const Lines = ({ of }: { of: readonly string[] }) => (
  <AlertDescription>
    <ul>
      {of.map((line) => (
        <li key={line}>{line}</li>
      ))}
    </ul>
  </AlertDescription>
)
