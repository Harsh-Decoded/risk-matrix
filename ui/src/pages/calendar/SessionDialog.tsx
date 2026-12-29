// One special session: the day, the segments, its hours and what it is for.
import { useState } from 'react'
import { FormDialog } from '@/components/app/FormDialog'
import { SeveralField, TextField } from '@/components/app/form'
import { overtakenBy } from '@/lib/deskLines'
import { istToday } from '@/lib/format'
import { faultOf, toTheField } from '@/lib/server/change'
import { presentLine, useLineChange } from '@/lib/server/deskLines'
import { SEGMENTS } from '@/lib/server/words.gen'
import { toast } from '@/lib/toast'
import type { LineDialogProps } from '@/workspace/DeskLinesTab'
import { draftOf, lineOf, NEW_SESSION, dayInWords, sessionInWords, sessionKey, sessionName, type Draft } from './sessions'

const FORM = 'special-session'
const SEGMENT_CHOICES = SEGMENTS.map((s) => ({ value: s.code, label: s.name }))

export function SessionDialog({ line, lines, onClose }: LineDialogProps) {
  const [draft, setDraft] = useState<Draft>(() => (line ? draftOf(line) : NEW_SESSION))
  const save = useLineChange('/api/special-sessions', ({ now }) => {
    toast.push({ tone: 'info', title: `Saved ${sessionName(now!)}`, body: sessionInWords(now!) })
    onClose()
  })
  const { isLate, present } = presentLine(save.error, line, lines, sessionKey)
  const field = (name: keyof Draft) => ({ id: `${FORM}-${name}`, fault: faultOf(save.error, name) })
  const change = (to: Partial<Draft>) => {
    setDraft((now) => ({ ...now, ...to }))
    if (Object.keys(to).some((name) => faultOf(save.error, name) !== null)) save.reset()
  }
  return (
    <FormDialog
      id={FORM}
      className="sm:max-w-lg"
      title={line ? `Change ${sessionName(line)}` : 'New special session'}
      description="Trading on a weekend or a holiday, or at other hours than usual. The times are in India."
      save={save}
      failed="The session was not saved"
      fields={Object.keys(NEW_SESSION)}
      overtaken={isLate ? overtakenBy(present, 'session', sessionInWords) : undefined}
      onSubmit={() => save.mutate({ was: present, now: lineOf(draft) }, { onError: toTheField(FORM) })}
      onClose={onClose}
    >
      <div className="grid gap-4 sm:grid-cols-3">
        <TextField {...field('date')} label="Day" hint={dayInWords(draft.date)} type="date" min={istToday()} autoFocus value={draft.date} onChange={(e) => change({ date: e.target.value })} />
        <TextField {...field('open')} label="Opens" placeholder="09:15" value={draft.open} onChange={(e) => change({ open: e.target.value })} />
        <TextField {...field('close')} label="Closes" placeholder="15:30" value={draft.close} onChange={(e) => change({ close: e.target.value })} />
      </div>
      <SeveralField {...field('segments')} label="Segments" values={draft.segments} options={SEGMENT_CHOICES} onChange={(segments) => change({ segments })} />
      <TextField {...field('occasion')} label="Occasion" maxLength={100} value={draft.occasion} onChange={(e) => change({ occasion: e.target.value })} />
    </FormDialog>
  )
}
