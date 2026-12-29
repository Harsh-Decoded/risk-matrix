// What a totals cell shows for its column, picked by a right-click on it (or Total shows in the column menu): Sum, Min,
// Max, Average, Count or None, the first four for figures only (core/totals.ts says how the cell reads each).
import type { FooterSummary } from '@/grid/core/gridColumn'
import { ContextMenuGroup, ContextMenuLabel, ContextMenuRadioGroup, ContextMenuRadioItem } from '@/components/ui/context-menu'
import { TOTAL_KINDS, TOTAL_WORDS, totalFits } from '../core/totals'
import type { AnyCol } from './tableView'

export function TotalsMenuItems({ col, onPick }: { col: AnyCol; onPick: (s: FooterSummary) => void }) {
  return (
    <ContextMenuGroup>
      <ContextMenuLabel className="truncate">Total of {col.caption}</ContextMenuLabel>
      <ContextMenuRadioGroup value={col.summary} onValueChange={(v) => onPick(v as FooterSummary)}>
        {TOTAL_KINDS.map((k) => (
          <ContextMenuRadioItem key={k} value={k} closeOnClick disabled={!totalFits(col, k)}>
            {TOTAL_WORDS[k]}
          </ContextMenuRadioItem>
        ))}
      </ContextMenuRadioGroup>
    </ContextMenuGroup>
  )
}
