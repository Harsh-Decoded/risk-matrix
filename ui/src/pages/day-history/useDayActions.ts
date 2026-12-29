// What a line of a client's day opens.
import { useCallback } from 'react'
import { ListIcon, UserIcon } from 'lucide-react'
import type { RowAction } from '@/grid/types'
import { clientWindow } from '@/lib/clientWindow'
import type { WhichHeld } from './data'

type ClientDay = { day: string; client: string }

export function useDayActions(onHeld: (which: WhichHeld) => void) {
  const open = useCallback(({ day, client }: ClientDay) => onHeld({ day, client }), [onHeld])
  const rowMenu = useCallback(
    (r: ClientDay): RowAction[] => [
      { label: 'Positions at the end of the day', icon: ListIcon, onSelect: () => open(r) },
      { label: 'Open the client', icon: UserIcon, onSelect: () => clientWindow.open(r.client) },
    ],
    [open],
  )
  return { open, rowMenu }
}
