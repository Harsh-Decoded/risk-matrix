// Boxes and rows with an app-specific ground or edge, each wrapped over its stock shadcn component (components/ui stays
// as shadcn ships it): the warning callout, the grid's card frame, the severity row,
// the shell's page panel.
import type { ComponentProps } from 'react'
import { Alert } from '@/components/ui/alert'
import { Card } from '@/components/ui/card'
import { Item } from '@/components/ui/item'
import { SidebarInset } from '@/components/ui/sidebar'
import { cn } from '@/lib/utils'

/** The warning callout (lost link): Alert in the warning tone. */
export function WarningAlert({ className, ...props }: ComponentProps<typeof Alert>) {
  return <Alert className={cn('text-warning *:data-[slot=alert-description]:text-warning/90', className)} {...props} />
}

/**
 * The shared grid's frame: stock Card without its inner padding and gap, since the toolbar, the grouping bar and the
 * rows sit edge to edge inside it.
 */
export function GridCard({ className, ...props }: ComponentProps<typeof Card>) {
  return <Card className={cn('gap-0 py-0', className)} {...props} />
}

export type Severity = 'critical' | 'warning' | 'info'
const EDGE: Record<Severity, string> = {
  critical: 'border-l-destructive',
  warning: 'border-l-warning',
  info: 'border-l-muted-foreground',
}
const GROUND: Record<Severity, string> = { critical: 'bg-destructive/8', warning: 'bg-warning/8', info: 'bg-muted' }

/**
 * A list row with its severity: a 4 px left border in the severity colour, a line below, square corners, and the
 * severity ground only while `unread` (notifications).
 */
export function SeverityItem({ severity, unread, className, ...props }: { severity: Severity; unread: boolean } & ComponentProps<typeof Item>) {
  return (
    <Item
      className={cn('rounded-none border-t-0 border-r-0 border-b-border border-l-4', EDGE[severity], unread && GROUND[severity], className)}
      {...props}
    />
  )
}

/**
 * The page area of the shell: stock SidebarInset (the page ground) as a rounded panel standing on the darker shell
 * ground, so the page parts from the sidebar and top bar by tone, with no lines.
 */
export function PagePanel({ className, ...props }: ComponentProps<typeof SidebarInset>) {
  return <SidebarInset className={cn('overflow-clip rounded-xl', className)} {...props} />
}
