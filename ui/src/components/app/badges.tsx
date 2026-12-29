// Badges with the app's tones, wrapped over the stock shadcn Badge (components/ui stays as shadcn ships it): a state in
// words, and the count over an icon button.
import type { ComponentProps } from 'react'
import { Badge } from '@/components/ui/badge'
import { cn } from '@/lib/utils'
import { severityName } from '@/lib/words'

export type Tone = 'success' | 'warning' | 'destructive' | 'info' | 'accent' | 'neutral'

const SOFT: Record<Exclude<Tone, 'destructive' | 'neutral'>, string> = {
  success: 'border-transparent bg-success/12 text-success',
  warning: 'border-transparent bg-warning/12 text-warning',
  info: 'border-transparent bg-info/12 text-info',
  accent: 'border-transparent bg-primary/12 text-primary',
}

/** A state in words on its tone: success (up, open), warning, destructive (down), info, accent (new), neutral. */
export function StatusBadge({ tone, className, ...props }: { tone: Tone } & ComponentProps<typeof Badge>) {
  if (tone === 'destructive') return <Badge variant="destructive" className={className} {...props} />
  if (tone === 'neutral') return <Badge variant="secondary" className={className} {...props} />
  return <Badge variant="outline" className={cn(SOFT[tone], className)} {...props} />
}

const OF_SEVERITY: Record<string, Tone> = { breach: 'destructive', warning: 'warning' }

/** How bad it is: a breach, a warning, or within what is allowed. */
export function SeverityBadge({ severity }: { severity: string | null }) {
  return <StatusBadge tone={OF_SEVERITY[severity ?? ''] ?? 'success'}>{severityName(severity)}</StatusBadge>
}

/** The small round count over an icon button's top-right corner (the alerts): a solid fill. null = not known. */
export function CountBadge({ count, tone }: { count: number | null; tone: 'destructive' | 'warning' }) {
  return (
    <Badge
      aria-hidden="true"
      className={cn(
        'absolute -top-0.5 -right-0.5 h-4 min-w-4 rounded-full border-transparent px-1 text-[10px] leading-none tabular-nums',
        tone === 'destructive' ? 'bg-destructive text-card' : 'bg-warning text-card',
      )}
    >
      {count === null ? '?' : count > 99 ? '99+' : count}
    </Badge>
  )
}
