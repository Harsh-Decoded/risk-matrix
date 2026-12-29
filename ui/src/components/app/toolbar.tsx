// Controls of a toolbar, on stock shadcn components, with a state that shows on any toolbar ground: the stock "on" look is
// the grey the row itself is painted with.
// - ToolbarToggle: an on or off filter (Only open). On = the soft primary tint of a selected row, with a tick.
// - ToolbarChoice + ToolbarChoiceItem: pick one of a few (the Segment row). One joined box on the page ground, the
//   picked item tinted. It does not wrap its arrows: Right on the last item goes on to the next toolbar item.
// - FilterTiles + FilterTile: a row of bigger filters, each a few lines (a name, a figure, a line of words).
// - RefreshButton: asks the server for the page's rows again, for pages without live updates.
// - ToolbarToolButton: a grid toolbar's tool with its word (Group by, Columns, Look …), on a ground mixed from the text
//   colour onto the card, so it shows on the card in light and dark alike; no border.
// - ToolbarExportButton: a grid's Export in the success green, icon only or with its word (`withText`).
import { CheckIcon, RefreshCwIcon } from 'lucide-react'
import type { ComponentProps } from 'react'
import { Button } from '@/components/ui/button'
import { Toggle } from '@/components/ui/toggle'
import { ToggleGroup, ToggleGroupItem } from '@/components/ui/toggle-group'

/** The picked or on look: primary 15 % (the selected row's tint), primary text. */
const TINT = 'aria-pressed:bg-primary/15 aria-pressed:text-primary'

/** An on or off filter in a toolbar: tinted with a tick while on. */
export function ToolbarToggle({ pressed, children, ...props }: Omit<ComponentProps<typeof Toggle>, 'variant' | 'size' | 'className'> & { pressed: boolean }) {
  return (
    <Toggle variant="outline" size="sm" pressed={pressed} className={`${TINT} aria-pressed:border-primary/60`} {...props}>
      {pressed && <CheckIcon data-icon="inline-start" />}
      {children}
    </Toggle>
  )
}

/** Pick one of a few in a toolbar (the Segment row): one joined box. */
export function ToolbarChoice(props: Omit<ComponentProps<typeof ToggleGroup>, 'variant' | 'size' | 'spacing' | 'loopFocus' | 'className'>) {
  return <ToggleGroup variant="outline" size="sm" spacing={0} loopFocus={false} {...props} />
}

/** One item of a ToolbarChoice: the page ground, tinted when picked. */
export function ToolbarChoiceItem(props: Omit<ComponentProps<typeof ToggleGroupItem>, 'className'>) {
  return <ToggleGroupItem className={`bg-background ${TINT}`} {...props} />
}

/** At most one tile is on, and none means everything. Arrows move between tiles, Space and Enter pick. */
export function FilterTiles(props: Omit<ComponentProps<typeof ToggleGroup>, 'variant' | 'size' | 'spacing' | 'className'>) {
  return <ToggleGroup variant="outline" spacing={2} className="flex-wrap justify-start" {...props} />
}

export function FilterTile(props: Omit<ComponentProps<typeof ToggleGroupItem>, 'className'>) {
  return <ToggleGroupItem className={`h-auto flex-col items-start gap-0.5 bg-card px-3 py-1.5 text-left ${TINT}`} {...props} />
}

/** Reads a page's rows again; it turns while they are on their way. */
export function RefreshButton({ onRefresh, busy }: { onRefresh: () => void; busy: boolean }) {
  return (
    <Button variant="outline" size="sm" onClick={onRefresh} disabled={busy} focusableWhenDisabled>
      <RefreshCwIcon data-icon="inline-start" className={busy ? 'motion-safe:animate-spin' : undefined} />
      Refresh
    </Button>
  )
}

/** The tool ground: the text colour mixed onto the card (the stock secondary is the card's own muted, near invisible on it). */
const TOOL_GROUND =
  'bg-[color-mix(in_oklab,var(--foreground)_9%,var(--card))] hover:bg-[color-mix(in_oklab,var(--foreground)_15%,var(--card))] aria-expanded:bg-[color-mix(in_oklab,var(--foreground)_15%,var(--card))]'

/** A grid toolbar's tool with its word: filled, no border. `className` is layout only (the in-use dot's `relative`). */
export function ToolbarToolButton({ className, ...props }: Omit<ComponentProps<typeof Button>, 'variant' | 'size'>) {
  return <Button variant="secondary" size="sm" className={className ? `${TOOL_GROUND} ${className}` : TOOL_GROUND} {...props} />
}

/** A grid toolbar's Export button, on the success colour: icon only, or with its word. */
export function ToolbarExportButton({ withText, ...props }: Omit<ComponentProps<typeof Button>, 'variant' | 'size' | 'className'> & { withText?: boolean }) {
  return <Button variant="default" size={withText ? 'sm' : 'icon-sm'} className="bg-success text-success-foreground hover:bg-success/85" {...props} />
}
