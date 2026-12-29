// A list of records to pick one from (the clients of a user): stock ItemGroup + Item
// rendered as buttons, the picked one on the muted ground with aria-current. Up / Down / Home / End move between the
// rows; Tab leaves the list.
import type { KeyboardEvent, ReactNode } from 'react'
import { Item, ItemGroup } from '@/components/ui/item'

function onArrows(e: KeyboardEvent<HTMLDivElement>) {
  if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) return
  const rows = [...e.currentTarget.querySelectorAll<HTMLElement>('button[data-slot="item"]')]
  const at = rows.indexOf(document.activeElement as HTMLElement)
  if (at < 0) return
  e.preventDefault()
  const next = e.key === 'Home' ? 0 : e.key === 'End' ? rows.length - 1 : at + (e.key === 'ArrowDown' ? 1 : -1)
  rows[Math.max(0, Math.min(rows.length - 1, next))]?.focus()
}

export function PickList({ label, children, className }: { label: string; children: ReactNode; className?: string }) {
  return (
    // the rows are the focusable buttons; the wrapper only routes the arrows between them
    // oxlint-disable-next-line jsx-a11y/no-static-element-interactions
    <div onKeyDown={onArrows} className={className}>
      <ItemGroup className="gap-1" aria-label={label}>
        {children}
      </ItemGroup>
    </div>
  )
}

/** One row of a PickList: a button that picks its record (`picked` = the one shown now). */
export function PickItem({
  picked,
  onPick,
  label,
  children,
  className,
}: {
  picked: boolean
  onPick: () => void
  /** the row's full name for screen readers */
  label: string
  children: ReactNode
  className?: string
}) {
  return (
    <Item
      variant={picked ? 'muted' : 'default'}
      size="xs"
      className={className}
      render={<button type="button" aria-label={label} aria-current={picked || undefined} onClick={onPick} />}
    >
      {children}
    </Item>
  )
}
