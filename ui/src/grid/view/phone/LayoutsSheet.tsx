// The layouts on a phone: every saved layout in a list, one tap to switch, a copy of the open one, and what the tabs of
// the wide grid show beside them (a waiting change, auto save). Naming, sharing and files stay with the tabs.
import { CheckIcon, CopyIcon, LayersIcon, SaveIcon, UndoIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Field, FieldGroup, FieldLabel } from '@/components/ui/field'
import { ItemActions, ItemContent, ItemDescription, ItemTitle } from '@/components/ui/item'
import { Switch } from '@/components/ui/switch'
import { PickItem, PickList } from '@/components/app/PickList'
import { Note } from '@/components/app/text'
import type { Sheets } from '../../useSheets'
import { OPEN_MARK } from './look'
import { PhoneSheet } from './PhoneSheet'

export function LayoutsSheet({ open, onClose, sheets, onSets }: { open: boolean; onClose: () => void; sheets: Sheets; onSets: () => void }) {
  const waiting = sheets.waiting
  const pick = (id: number | null) => {
    sheets.select(id)
    onClose()
  }
  return (
    <PhoneSheet open={open} onClose={onClose} title="Layouts" about="A layout is a saved look of this grid: its levels, columns, sort and filters.">
      <FieldGroup>
        <PickList label="Layouts">
          {sheets.tabs.map((t) => {
            const here = t.id === sheets.active
            return (
              <PickItem key={t.id ?? 'built-in'} picked={here} onPick={() => pick(t.id)} label={`${t.name}${t.own ? '' : ', shared with you'}${here ? ', open now' : ''}`}>
                <ItemContent>
                  <ItemTitle>{t.name}</ItemTitle>
                  {!t.own && <ItemDescription>Shared with you</ItemDescription>}
                </ItemContent>
                {here && (
                  <ItemActions>
                    <CheckIcon className={OPEN_MARK} />
                  </ItemActions>
                )}
              </PickItem>
            )
          })}
        </PickList>
        {sheets.readOnly && sheets.unsaved && <Note>Shared layout: your changes are not saved. Copy it to keep them.</Note>}
        {sheets.marked(sheets.active) && (
          <Field orientation="horizontal">
            {waiting && (
              <Button size="lg" onClick={sheets.save}>
                <SaveIcon data-icon="inline-start" />
                Save changes
              </Button>
            )}
            <Button variant="outline" size="lg" onClick={sheets.discard}>
              <UndoIcon data-icon="inline-start" />
              Discard changes
            </Button>
          </Field>
        )}
        <Field orientation="horizontal" className="justify-between">
          <FieldLabel htmlFor="grid-phone-autosave">Auto save changes</FieldLabel>
          <Switch id="grid-phone-autosave" checked={sheets.autoSave} onCheckedChange={(on) => sheets.setAutoSave(on)} />
        </Field>
        <Field orientation="horizontal" className="flex-wrap">
          <Button
            variant="outline"
            size="lg"
            onClick={() => {
              void sheets.duplicate()
              onClose()
            }}
          >
            <CopyIcon data-icon="inline-start" />
            New layout, a copy of this one
          </Button>
          <Button variant="outline" size="lg" onClick={onSets}>
            <LayersIcon data-icon="inline-start" />
            Layout sets…
          </Button>
        </Field>
      </FieldGroup>
    </PhoneSheet>
  )
}
