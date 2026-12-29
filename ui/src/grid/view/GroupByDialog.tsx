// Group by: the levels (any column, outermost first) and how they show: as bands (each open row's table under it, the
// default) or as boxed sub-tables. Changes apply at once. Open down to opens every group down to a level.
import { useRef } from 'react'
import { ArrowDownIcon, ArrowUpIcon, XIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldGroup, FieldLegend, FieldSet, FieldTitle } from '@/components/ui/field'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { ComboField } from '@/components/app/form'
import { ToolbarChoice, ToolbarChoiceItem } from '@/components/app/toolbar'
import { MODE_WORDS, SUB_MODES, type SubMode } from '../core/sheet'

const swap = (list: readonly string[], a: number, b: number) => {
  const next = [...list]
  ;[next[a], next[b]] = [next[b] as string, next[a] as string]
  return next
}

export function GroupByDialog({
  open,
  onOpenChange,
  finalFocus,
  mode,
  onMode,
  levels,
  options,
  onLevels,
  onOpenTo,
  quiet,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  finalFocus?: () => HTMLElement | boolean
  mode: SubMode
  onMode: (m: SubMode) => void
  levels: readonly { id: string; header: string }[]
  options: readonly { value: string; label: string }[]
  onLevels: (ids: string[]) => void
  /** opens every group down to a level (1 = the first level's groups) */
  onOpenTo: (depth: number) => void
  /** on a phone: Done takes the focus, as the first box would open the keyboard over the levels */
  quiet?: boolean
}) {
  const ids = levels.map((l) => l.id)
  const set = (next: string[]) => onLevels([...new Set(next)])
  const done = useRef<HTMLButtonElement>(null)
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogFrame className="sm:max-w-md" finalFocus={finalFocus} initialFocus={quiet ? done : undefined}>
        <DialogHeader>
          <DialogTitle>Group by</DialogTitle>
          <DialogDescription>Pick a column per level, outermost first. The arrows move a level; an x removes it and keeps the others.</DialogDescription>
        </DialogHeader>
        <DialogBody>
          <FieldGroup>
            <Field orientation="horizontal">
              <FieldTitle id="grid-show-as">Show as</FieldTitle>
              <ToolbarChoice value={[mode]} onValueChange={(v) => v[0] && v[0] !== mode && onMode(v[0] as SubMode)} aria-labelledby="grid-show-as">
                {SUB_MODES.map((m) => (
                  <ToolbarChoiceItem key={m} value={m}>
                    {MODE_WORDS[m]}
                  </ToolbarChoiceItem>
                ))}
              </ToolbarChoice>
            </Field>
            <FieldSet>
              <FieldLegend variant="label">Levels</FieldLegend>
              <FieldGroup className="gap-2">
                {Array.from({ length: Math.min(ids.length + 1, Math.max(1, options.length)) }, (_, i) => (
                  <Field key={`${i}:${ids[i] ?? ''}`} orientation="horizontal" className="gap-1">
                    <ComboField
                      required
                      value={ids[i] ?? ''}
                      onValueChange={(v) => {
                        const next = [...ids]
                        next[i] = v
                        set(next)
                      }}
                      options={options.filter((o) => o.value === ids[i] || !ids.includes(o.value))}
                      placeholder={i === 0 ? 'Search a column' : 'Then by…'}
                      empty="No column matches"
                      aria-label={i === 0 ? 'Group by: type to search the columns' : `Then group by, level ${i + 1}: type to search`}
                      className="min-w-0 flex-1"
                    />
                    {ids[i] !== undefined && (
                      <>
                        <Button variant="ghost" size="icon-sm" disabled={i === 0} onClick={() => set(swap(ids, i, i - 1))} aria-label={`Move level ${i + 1} up`} title="Move this level up">
                          <ArrowUpIcon />
                        </Button>
                        <Button variant="ghost" size="icon-sm" disabled={i === ids.length - 1} onClick={() => set(swap(ids, i, i + 1))} aria-label={`Move level ${i + 1} down`} title="Move this level down">
                          <ArrowDownIcon />
                        </Button>
                        <Button variant="ghost" size="icon-sm" onClick={() => set(ids.filter((_, j) => j !== i))} aria-label={`Remove level ${i + 1}`} title="Remove this level">
                          <XIcon />
                        </Button>
                      </>
                    )}
                  </Field>
                ))}
              </FieldGroup>
            </FieldSet>
            {levels.length > 0 && (
              <Field>
                <FieldTitle id="grid-open-to">Open down to</FieldTitle>
                <div role="group" aria-labelledby="grid-open-to" className="flex flex-wrap gap-1">
                  {levels.map((l, i) => (
                    <Button key={l.id} variant="outline" size="sm" onClick={() => onOpenTo(i + 1)}>
                      {l.header}
                    </Button>
                  ))}
                </div>
              </Field>
            )}
          </FieldGroup>
        </DialogBody>
        <DialogFooter>
          <Button ref={done} onClick={() => onOpenChange(false)}>
            Done
          </Button>
        </DialogFooter>
      </DialogFrame>
    </Dialog>
  )
}
