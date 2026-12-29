// The sub-table whose title and header stay at the top of the scrolled list: the one the first row below them belongs
// to, so a row never stands under another table's captions. A deeper table's own header comes up over them and takes
// their place exactly where they are; until then only the part above it shows.
import { bandChain, type BandItem } from './bands'
import type { Offsets } from './offsets'

export type StuckBand = {
  /** the index of the band's title */
  band: number
  /** px of its title and header that show (all of them, but for a deeper table's header coming up) */
  shown: number
}

/**
 * `top` = px scrolled; `title` and `head` = the heights of a band's title and header lines (0 = its title takes no line
 * of the list). None while the first row is one of the top table, or its band's own header is in view.
 */
export function stuckBand(items: readonly BandItem<unknown>[], offsets: Offsets, top: number, title: number, head: number): StuckBand | null {
  if (!items.length) return null
  const block = title + head
  const chain = bandChain(items, offsets.indexAt(top + block))
  let shown = block
  for (let i = chain.length - 1; i >= 0; i--) {
    const band = chain[i]!
    // where the band's own title and header stand in the list (a box has a gap above them)
    const own = offsets.start(band + 1) - title
    if (own < top) return { band, shown }
    shown = Math.min(block, own - top)
  }
  return null
}
