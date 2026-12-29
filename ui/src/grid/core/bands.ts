// Sub-tables as bands of one list. A row that opens shows the next table right under it: a title line ("Positions of
// C002"), that table's own column header, its rows and its totals. Every band is part of the one list the grid
// scrolls, so there is one vertical and one sideways scrollbar, however deep the tables go; the header of the band
// being read stays at the top while its rows scroll by.

/** What a table level offers: its rows under an opened row of the level above (null = the top table). */
export type BandSource<R> = {
  /** the table a band of rows under `owner` is drawn with, and its rows; null = `owner` opens nothing */
  open: (owner: R | null, depth: number) => { table: number; rows: readonly R[]; title: string } | null
  /** a row's key, unique in its table under its owner (the band's key is joined in front) */
  key: (row: R) => string
  /** whether a row is open (by its full key) */
  isOpen: (key: string) => boolean
  /** whether a row can open (it has a table under it) */
  canOpen: (row: R, depth: number) => boolean
}

type Common = {
  /** stable across rebuilds: the open set, focus and recycled rows follow it */
  key: string
  /** the table whose columns draw the item */
  table: number
  /** 0 = the top table */
  depth: number
  /** the index of the band title the item belongs to (-1 = the top table) */
  band: number
}

export type BandItem<R> =
  | (Common & { kind: 'row'; row: R; open: boolean; canOpen: boolean })
  | (Common & {
      kind: 'title'
      /** the index of the row that opened the band */
      owner: number
      /** the index of the band's totals line (its last item) */
      end: number
      text: string
    })
  | (Common & { kind: 'head' })
  | (Common & { kind: 'foot'; rows: readonly R[] })

/** Flattens the top table and every open band under it into one list. */
export function flattenBands<R>(src: BandSource<R>, maxDepth = 8): BandItem<R>[] {
  const out: BandItem<R>[] = []
  const top = src.open(null, 0)
  if (!top) return out
  const walk = (rows: readonly R[], table: number, depth: number, band: number, prefix: string) => {
    for (const row of rows) {
      const key = `${prefix}${src.key(row)}`
      const canOpen = depth < maxDepth && src.canOpen(row, depth)
      const open = canOpen && src.isOpen(key)
      const at = out.length
      out.push({ kind: 'row', key, table, depth, band, row, open, canOpen })
      if (!open) continue
      const sub = src.open(row, depth + 1)
      if (!sub) continue
      const title = out.length
      const subKey = `${key}\u0002`
      const titleItem: Extract<BandItem<R>, { kind: 'title' }> = {
        kind: 'title',
        key: `${subKey}title`,
        table: sub.table,
        depth: depth + 1,
        band: title,
        owner: at,
        end: title,
        text: sub.title,
      }
      out.push(titleItem)
      out.push({ kind: 'head', key: `${subKey}head`, table: sub.table, depth: depth + 1, band: title })
      walk(sub.rows, sub.table, depth + 1, title, subKey)
      titleItem.end = out.length
      out.push({ kind: 'foot', key: `${subKey}foot`, table: sub.table, depth: depth + 1, band: title, rows: sub.rows })
    }
  }
  walk(top.rows, top.table, 0, -1, '')
  return out
}

/**
 * The bands an item sits in, outermost first (indices of their titles; a title belongs to its own band). The sticky
 * header shows the innermost one's title and column header while its rows pass under the grid's own header.
 */
export function bandChain<R>(items: readonly BandItem<R>[], index: number): number[] {
  const chain: number[] = []
  let b = items[index]?.band ?? -1
  while (b >= 0) {
    chain.unshift(b)
    const t = items[b]
    b = t?.kind === 'title' ? (items[t.owner]?.band ?? -1) : -1
  }
  return chain
}

/**
 * The band a line belongs to, as a lasting id: '' for the top table, else the key of the row that opened the band. Lines
 * of one band share it, so the cursor's column can light inside its band only.
 */
export function bandId(item: { key: string; band: number }): string {
  return item.band < 0 ? '' : item.key.slice(0, item.key.lastIndexOf('\u0002') + 1)
}
