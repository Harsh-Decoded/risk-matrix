// The one line over the grid on a phone, in place of the layout tabs and the toolbar: the open layout (a tap lists the
// others), and at the right Collapse all, Filter and the rest of the tools, each with a dot while it is in use.
import type { ComponentProps, Ref } from 'react'
import { ChevronDownIcon, ChevronsDownUpIcon, FunnelIcon, SlidersHorizontalIcon, type LucideIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { cn } from '@/lib/utils'
import { IN_USE_DOT, UNSAVED_DOT } from '../look'
import { BAR_LAYOUT, PHONE_BAR } from './look'

function BarTool({ label, icon: Icon, inUse, ...props }: ComponentProps<typeof Button> & { label: string; icon: LucideIcon; inUse?: boolean }) {
  return (
    <Button variant="ghost" size="icon-lg" className="relative" aria-label={inUse ? `${label}, in use` : label} title={label} {...props}>
      <Icon />
      {inUse && <span aria-hidden className={IN_USE_DOT} />}
    </Button>
  )
}

export function PhoneBar(p: {
  layout: string
  /** the open layout has a change that is not saved */
  unsaved: boolean
  onLayouts: () => void
  /** none: the grid has no levels to collapse */
  onCollapseAll?: () => void
  /** a line is open */
  anyOpen: boolean
  filtered: boolean
  onFilter: () => void
  onTools: () => void
  /** the tools' button: the windows opened from the tools give the focus back to it */
  toolsRef: Ref<HTMLButtonElement>
}) {
  return (
    <div className={PHONE_BAR}>
      <Button variant="ghost" size="lg" className="min-w-0 shrink" onClick={p.onLayouts} aria-haspopup="dialog" aria-label={`Layout ${p.layout}${p.unsaved ? ', changed' : ''}: pick another`}>
        <span className={BAR_LAYOUT}>{p.layout}</span>
        {/* a long name is cut short, never the dot after it */}
        {p.unsaved && <span aria-hidden className={cn(UNSAVED_DOT, 'shrink-0')} />}
        <ChevronDownIcon data-icon="inline-end" />
      </Button>
      <span className="ml-auto flex shrink-0 gap-0.5">
        {p.onCollapseAll && <BarTool label="Collapse all" icon={ChevronsDownUpIcon} disabled={!p.anyOpen} onClick={p.onCollapseAll} />}
        <BarTool label="Filter" icon={FunnelIcon} inUse={p.filtered} aria-haspopup="dialog" onClick={p.onFilter} />
        <BarTool label="More tools" icon={SlidersHorizontalIcon} aria-haspopup="dialog" ref={p.toolsRef} onClick={p.onTools} />
      </span>
    </div>
  )
}
