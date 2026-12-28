// The filter editor: opened from the toolbar's Filter button. Each group is a box with its own Match all / any, its
// conditions and its groups, nested as deep as the browser allows (FILTER_MAX_DEPTH); a sentence under it reads the
// whole filter. Edits wait for Apply, which keeps only finished lines, so a half-typed condition never
// filters; Cancel and Esc leave the grid's filter as it was. The header funnels' conditions are the root box's own
// lines. Saved filters load into the editor, Save as stores what it shows.
import { useEffect, useId, useRef, useState, type ReactNode } from 'react'
import { PlusIcon, Trash2Icon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Field, FieldDescription, FieldGroup } from '@/components/ui/field'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { SelectField } from '@/components/app/form'
import { ToolbarChoice, ToolbarChoiceItem } from '@/components/app/toolbar'
import { Note } from '@/components/app/text'
import { FILTER_MAX_DEPTH, condProblem, defaultOp, describe, emptyFilter, isGroup, prune, type Cond, type FilterKind, type FilterNode, type Group, type Scalar } from '@/lib/filters'
import type { SignedInUser } from '@/lib/server/types'
import { OpMenu, Operands, withOp } from './CondEditor'
import { FilterSets } from './FilterSets'

export type FieldInfo = { id: string; caption: string; kind: FilterKind }

type EditorProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** where the focus goes when the editor closes (the Filter button) */
  finalFocus?: () => HTMLElement | boolean
  gridId: string
  filter: Group
  onApply: (g: Group) => void
  title: string
  /** the line under the title */
  about: string
  fields: readonly FieldInfo[]
  domain: (field: string) => Scalar[]
  /** a field's name as the sentence reads it (no display unit: filter values are in rupees) */
  captionOf: (field: string) => string
  user: SignedInUser | null
}

export function FilterEditor(p: EditorProps) {
  // the draft starts from the grid's filter each time the editor opens
  const [draft, setDraft] = useState<Group>(p.filter)
  const [wasOpen, setWasOpen] = useState(p.open)
  if (p.open !== wasOpen) {
    setWasOpen(p.open)
    if (p.open) setDraft(p.filter)
  }
  // the sentence reads what will filter: lines still being typed are left out
  const applied = prune(draft, (f) => p.fields.find((x) => x.id === f)?.kind)
  const sentence = applied.items.length ? describe(applied, p.captionOf).replace(/^\((.*)\)$/, '$1') : null
  const formId = useId()
  return (
    <Dialog open={p.open} onOpenChange={p.onOpenChange}>
      <DialogFrame className="sm:max-w-3xl" finalFocus={p.finalFocus}>
        <form
          id={formId}
          className="contents"
          onSubmit={(e) => {
            e.preventDefault()
            p.onApply(applied)
            p.onOpenChange(false)
          }}
        >
          <DialogHeader>
            <DialogTitle>{p.title}</DialogTitle>
            <DialogDescription>{p.about}</DialogDescription>
          </DialogHeader>
          <DialogBody>
            <FieldGroup className="gap-2">
              <GroupBox group={draft} onChange={setDraft} fields={p.fields} domain={p.domain} depth={1} />
              {sentence && <Note>Reads: {sentence}</Note>}
            </FieldGroup>
          </DialogBody>
          <DialogFooter>
            <span className="mr-auto flex items-center gap-1">
              <FilterSets gridId={p.gridId} filter={draft} onApply={setDraft} user={p.user} />
            </span>
            <Button
              type="button"
              variant="outline"
              disabled={draft.items.length === 0}
              onClick={() => setDraft(emptyFilter())}
            >
              Clear all
            </Button>
            <Button type="button" variant="outline" onClick={() => p.onOpenChange(false)}>
              Cancel
            </Button>
            <Button type="submit" form={formId}>
              Apply
            </Button>
          </DialogFooter>
        </form>
      </DialogFrame>
    </Dialog>
  )
}

function GroupBox({
  group,
  onChange,
  onRemove,
  fields,
  domain,
  depth,
}: {
  group: Group
  onChange: (g: Group) => void
  onRemove?: () => void
  fields: readonly FieldInfo[]
  domain: (field: string) => Scalar[]
  depth: number
}) {
  const first = fields[0]
  const box = useRef<HTMLDivElement>(null)
  const set = (i: number, n: FilterNode | null) => {
    const items = [...group.items]
    if (n) items[i] = n
    else items.splice(i, 1)
    onChange({ ...group, items })
  }
  const blank = (): Cond | null => (first ? { field: first.id, op: defaultOp(first.kind), value: '' } : null)
  // the new line's column box takes the focus once it is drawn, so a condition is typed in one go
  const focusNew = useRef(false)
  const count = group.items.length
  useEffect(() => {
    if (!focusNew.current) return
    focusNew.current = false
    const own = [...(box.current?.querySelectorAll<HTMLElement>('[data-cond]') ?? [])].filter((el) => el.closest('[data-filter-group]') === box.current)
    own.at(-1)?.querySelector<HTMLElement>('button, input')?.focus()
  }, [count])
  const addCond = () => {
    const c = blank()
    if (!c) return
    focusNew.current = true
    onChange({ ...group, items: [...group.items, c] })
  }
  const addGroup = () => {
    const c = blank()
    if (!c) return
    onChange({ ...group, items: [...group.items, { join: group.join === 'and' ? 'or' : 'and', items: [c] }] })
  }
  return (
    <Card size="sm" ref={box} data-filter-group="">
      <CardContent>
        <FieldGroup className="gap-1.5">
          <Field orientation="horizontal" className="gap-2">
            {/* the picked way is tinted (a stock toggle's "on" grey did not show on the card) */}
            <ToolbarChoice value={[group.join]} onValueChange={(v) => v[0] && onChange({ ...group, join: v[0] as Group['join'] })} aria-label="Rows must match">
              <ToolbarChoiceItem value="and">Match all of these</ToolbarChoiceItem>
              <ToolbarChoiceItem value="or">Match any of these</ToolbarChoiceItem>
            </ToolbarChoice>
            {onRemove && (
              <Button type="button" variant="ghost" size="icon-xs" className="ml-auto" onClick={onRemove} aria-label="Remove this group" title="Remove this group">
                <Trash2Icon />
              </Button>
            )}
          </Field>
          {group.items.length === 0 && <FieldDescription>No conditions yet: every row shows.</FieldDescription>}
          {group.items.map((it, i) =>
            isGroup(it) ? (
              <GroupBox key={i} group={it} onChange={(g) => set(i, g)} onRemove={() => set(i, null)} fields={fields} domain={domain} depth={depth + 1} />
            ) : (
              <CondRow key={i} cond={it} onChange={(c) => set(i, c)} onRemove={() => set(i, null)} fields={fields} domain={domain} />
            ),
          )}
          <AddButtons>
            <Button type="button" variant="outline" size="sm" onClick={addCond} disabled={!first}>
              <PlusIcon data-icon="inline-start" />
              Condition
            </Button>
            {depth < FILTER_MAX_DEPTH && (
              <Button type="button" variant="outline" size="sm" onClick={addGroup} disabled={!first}>
                <PlusIcon data-icon="inline-start" />
                Group
              </Button>
            )}
          </AddButtons>
        </FieldGroup>
      </CardContent>
    </Card>
  )
}

const AddButtons = ({ children }: { children: ReactNode }) => <div className="flex gap-1.5">{children}</div>

function CondRow({
  cond,
  onChange,
  onRemove,
  fields,
  domain,
}: {
  cond: Cond
  onChange: (c: Cond) => void
  onRemove: () => void
  fields: readonly FieldInfo[]
  domain: (field: string) => Scalar[]
}) {
  const f = fields.find((x) => x.id === cond.field)
  const kind = f?.kind ?? 'text'
  const problem = condProblem(cond, f?.kind)
  return (
    <Field orientation="horizontal" className="flex-wrap gap-1.5" data-cond="">
      <SelectField
        size="sm"
        className="w-44"
        aria-label="Column"
        value={cond.field}
        onValueChange={(id) => {
          const nf = fields.find((x) => x.id === id)
          if (nf) onChange({ field: id, op: nf.kind === kind ? cond.op : defaultOp(nf.kind), value: nf.kind === kind ? cond.value : '' })
        }}
        options={fields.map((x) => ({ value: x.id, label: x.caption }))}
      />
      <OpMenu kind={kind} op={cond.op} onChange={(op) => onChange(withOp(cond, op))} />
      <span className="flex min-w-40 flex-1">
        <Operands cond={cond} kind={kind} onChange={onChange} domain={() => domain(cond.field)} label={f?.caption ?? cond.field} />
      </span>
      <Button type="button" variant="ghost" size="icon-xs" onClick={onRemove} aria-label="Remove this condition" title="Remove this condition">
        <Trash2Icon />
      </Button>
      {problem && <FieldDescription className="w-full">{problem} (not applied yet)</FieldDescription>}
    </Field>
  )
}
