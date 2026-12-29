// Small pieces of text with one look each: a muted note, keycaps, a figure in a line of figures,
// text that wraps. Colours only through the shadcn variables in globals.css.
import type { ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { Kbd, KbdGroup } from '@/components/ui/kbd'
import { cn } from '@/lib/utils'

/** A line of secondary text under a heading or inside a card's header (status, what a list holds). */
export function Note({ children, className }: { children: ReactNode; className?: string }) {
  return <p className={cn('text-muted-foreground', className)}>{children}</p>
}

/** Keycaps for a shortcut written "Ctrl Shift N". */
export function Keys({ keys }: { keys: string }) {
  return (
    <KbdGroup>
      {keys.split(' ').map((k, i) => (
        <Kbd key={i}>{k}</Kbd>
      ))}
    </KbdGroup>
  )
}

/**
 * One figure in a line of figures (a grid's header): the label in words, the value in the mono face.
 * `tone` colours the value only when it needs attention (warning, destructive); `onClick` makes the figure a link-styled
 * button that acts on it.
 */
export function InlineStat({ label, children, tone, onClick, title }: { label: string; children: ReactNode; tone?: 'warning' | 'destructive'; onClick?: () => void; title?: string }) {
  const value = <span className={cn('font-mono', tone === 'warning' ? 'text-warning' : tone === 'destructive' ? 'text-destructive' : 'text-foreground')}>{children}</span>
  if (onClick)
    return (
      <Button variant="link" size="sm" className="h-auto px-0 font-normal text-muted-foreground" onClick={onClick} title={title}>
        {label} {value}
      </Button>
    )
  return (
    <span className="text-muted-foreground" title={title}>
      {label} {value}
    </span>
  )
}

/** Long unbroken text (file paths) wraps inside its box. */
export function Wrap({ children }: { children: ReactNode }) {
  return <span className="wrap-anywhere">{children}</span>
}
