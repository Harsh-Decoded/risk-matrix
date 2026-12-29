// One entry of the audit log in a sheet from the right: who did what, when and from where, then the change field by field.
import { Fragment, useState } from 'react'
import { Field, FieldLabel } from '@/components/ui/field'
import { ScrollArea } from '@/components/ui/scroll-area'
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet'
import { Switch } from '@/components/ui/switch'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { EmptyState } from '@/components/app/states'
import { Wrap } from '@/components/app/text'
import { useOpener } from '@/hooks/use-opener'
import { fmtTime } from '@/lib/format'
import type { AuditEntry } from '@/lib/server/types'
import { diffFields, type FieldChange } from '@/lib/values'

export function EntrySheet({ entry, onClose }: { entry: AuditEntry | null; onClose: () => void }) {
  const opener = useOpener(!!entry)
  return (
    <Sheet open={!!entry} onOpenChange={(open) => !open && onClose()}>
      <SheetContent className="gap-0 data-[side=right]:w-[min(48rem,100vw)] data-[side=right]:sm:max-w-none" finalFocus={opener}>
        {entry && <Entry key={entry.id} entry={entry} />}
      </SheetContent>
    </Sheet>
  )
}

function Entry({ entry }: { entry: AuditEntry }) {
  const [all, setAll] = useState(false)
  const fields = diffFields(entry.before, entry.after)
  const changed = fields.filter((f) => f.changed)
  const same = fields.length - changed.length
  const facts = [
    ['User', entry.user ?? 'Nobody was signed in'],
    ['From address', entry.address ?? 'The server itself'],
    ['What', entry.subject],
    ['Trace', entry.trace],
  ].filter(([, value]) => value)
  return (
    <>
      <SheetHeader>
        <SheetTitle>{entry.action_name}</SheetTitle>
        <SheetDescription>
          {fmtTime(entry.at)}, entry {entry.id}
        </SheetDescription>
      </SheetHeader>
      <ScrollArea className="min-h-0 flex-1 px-6 pb-6">
        <div className="flex flex-col gap-4">
          <dl className="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-1">
            {facts.map(([name, value]) => (
              <Fragment key={name}>
                <dt className="text-muted-foreground">{name}</dt>
                <dd>
                  <Wrap>{value}</Wrap>
                </dd>
              </Fragment>
            ))}
          </dl>
          {same > 0 && (
            <Field orientation="horizontal">
              <Switch id="audit-all" checked={all} onCheckedChange={setAll} />
              <FieldLabel htmlFor="audit-all">Show what stayed the same ({same})</FieldLabel>
            </Field>
          )}
          {fields.length ? <Changes fields={all ? fields : changed} /> : <EmptyState title="This entry has no values" />}
        </div>
      </ScrollArea>
    </>
  )
}

function Changes({ fields }: { fields: readonly FieldChange[] }) {
  const value = (text: string | null) => (text === null ? <span className="text-muted-foreground">Nothing</span> : <Wrap>{text}</Wrap>)
  return (
    <Table aria-label="The change, field by field">
      <TableHeader>
        <TableRow>
          <TableHead>Field</TableHead>
          <TableHead>Before</TableHead>
          <TableHead>After</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {fields.map((f) => (
          <TableRow key={f.path} className={f.changed ? undefined : 'text-muted-foreground'}>
            <TableCell className="align-top whitespace-normal">{f.field}</TableCell>
            <TableCell className="align-top whitespace-normal">{value(f.before)}</TableCell>
            <TableCell className="align-top whitespace-normal">{value(f.after)}</TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  )
}
