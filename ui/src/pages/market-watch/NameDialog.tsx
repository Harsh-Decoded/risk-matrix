// The name of a list, for a new one or another name.
import { useState } from 'react'
import { FormDialog } from '@/components/app/FormDialog'
import { TextField } from '@/components/app/form'

const NAME_LENGTH = 40
const ID = 'watch-list'

type Props = { title: string; name: string; taken: readonly string[]; onSave: (name: string) => void; onClose: () => void }

export function NameDialog({ title, name, taken, onSave, onClose }: Props) {
  const [text, setText] = useState(name)
  const wanted = text.trim()
  const isTaken = wanted !== name && taken.includes(wanted)
  const save = () => {
    onSave(wanted)
    onClose()
  }
  return (
    <FormDialog
      id={ID}
      title={title}
      description="Only you see your lists."
      save={{ isPending: false, error: null }}
      failed="The list was not saved"
      isReady={wanted !== '' && !isTaken}
      onSubmit={save}
      onClose={onClose}
    >
      <TextField id={`${ID}-name`} label="Name" maxLength={NAME_LENGTH} value={text} onChange={(e) => setText(e.target.value)} fault={isTaken ? 'You have a list with this name.' : null} />
    </FormDialog>
  )
}
