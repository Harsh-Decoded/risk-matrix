// A filter as its chips word it: the empty cells' tick (stored as '') reads "(blank)", as it does in the value list.
import { describe, isGroup, type FilterNode, type Group } from '@/lib/filters'
import type { RankFilter } from './sheet'
import { BLANK_LABEL } from './valueIndex'

const worded = (n: FilterNode): FilterNode => {
  if (isGroup(n)) return { ...n, items: n.items.map(worded) }
  return n.values?.includes('') ? { ...n, values: n.values.map((v) => (v === '' ? BLANK_LABEL : v)) } : n
}

/** The filter with every '' in a value list worded "(blank)"; the same shape, so a chip's index still names its item. */
const chipFilter = (g: Group): Group => ({ ...g, items: g.items.map(worded) })

/**
 * One table's chips in words: each condition (a group of them in brackets), then each top / bottom N, numbered from
 * `rankBase`. A level's table is named once per chip (`prefix`, "Family table: "), never once per condition inside it.
 */
export function chipLabels(filter: Group, ranks: readonly RankFilter[], name: (field: string) => string, prefix: string, rankBase: number): { index: number; label: string }[] {
  return [
    ...chipFilter(filter).items.map((it, index) => ({ index, label: `${prefix}${describe(it, name)}` })),
    ...ranks.map((r, k) => ({ index: rankBase + k, label: `${prefix}${name(r.field)}, ${r.dir} ${r.n}` })),
  ]
}
