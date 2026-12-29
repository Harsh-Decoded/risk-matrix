// The cursor and the selected block of one scroller. The cursor is a line's key and a column's id; the block runs from
// the anchor (where Shift started) to the cursor, inside one table of one band. Copy gives the block's values as
// tab-separated text (figures in rupees with their sign, no grouping), with the captions first on Ctrl Shift C.
import { useCallback, useMemo, useState } from 'react'
import { copyText } from '@/lib/clipboard'
import { toast } from '@/lib/toast'
import type { BandItem } from './core/bands'
import { blockText } from './core/copyBlock'
import type { Node } from './core/modes'
import { moveCursor, type Cursor, type Move } from './core/navigate'
import { selectionStats, statOf } from './core/totals'
import type { TableView } from './view/tableView'

const NONE: ReadonlySet<string> = new Set()

export function useCursor<T>(items: readonly BandItem<Node<T>>[], tables: readonly TableView<T>[]) {
  const index = useMemo(() => new Map(items.map((it, i) => [it.key, i])), [items])
  const [cursor, setCursor] = useState<Cursor | null>(null)
  const [anchor, setAnchor] = useState<Cursor | null>(null)
  const [focused, setFocused] = useState(false)
  const colsOf = useCallback((t: number) => tables[t]?.cols.map((c) => c.id) ?? [], [tables])
  const at = (k: string) => index.get(k) ?? -1

  const onMove = (move: Move, extend: boolean, page: number): Cursor | null => {
    const to = moveCursor(items, at, colsOf, cursor, move, page)
    if (!to) return null
    setAnchor(extend ? (anchor ?? cursor) : null)
    setCursor(to)
    return to
  }
  const onPick = (key: string, col: string, extend: boolean) => {
    setAnchor(extend ? (anchor ?? cursor) : null)
    setCursor({ key, col })
  }

  // the block: the lines of the anchor's table and band between the anchor and the cursor, and the columns between
  const block = useMemo(() => {
    if (!anchor || !cursor) return null
    const ia = index.get(anchor.key)
    const ic = index.get(cursor.key)
    if (ia === undefined || ic === undefined) return null
    const a = items[ia]
    const c = items[ic]
    const t = a ? tables[a.table] : undefined
    if (!a || !c || !t || a.table !== c.table || a.band !== c.band) return null
    const [r0, r1] = ia <= ic ? [ia, ic] : [ic, ia]
    const keys: string[] = []
    for (let i = r0; i <= r1; i++) {
      const it = items[i]
      if (it?.kind === 'row' && it.table === a.table && it.band === a.band) keys.push(it.key)
    }
    const ca = t.cols.findIndex((x) => x.id === anchor.col)
    const cc = t.cols.findIndex((x) => x.id === cursor.col)
    if (ca < 0 || cc < 0) return null
    const [c0, c1] = ca <= cc ? [ca, cc] : [cc, ca]
    return { table: a.table, keys, keySet: new Set(keys), cols: t.cols.slice(c0, c1 + 1) }
  }, [anchor, cursor, index, items, tables])

  const cellsOf = useCallback(
    function* () {
      if (!block) return
      const t = tables[block.table]
      if (!t) return
      for (const k of block.keys) {
        const it = items[index.get(k) ?? -1]
        if (it?.kind !== 'row') continue
        for (const c of block.cols) yield statOf(c, t.value(it.row, c))
      }
    },
    [block, tables, items, index],
  )
  const stats = useMemo(() => (block && block.keys.length * block.cols.length > 1 ? selectionStats(cellsOf()) : null), [block, cellsOf])

  const selectAll = () => {
    const i = cursor ? index.get(cursor.key) : undefined
    const it = i !== undefined ? items[i] : undefined
    const t = it ? tables[it.table] : undefined
    if (!it || !t || !t.cols.length) return
    const same = items.filter((x) => x.kind === 'row' && x.table === it.table && x.band === it.band)
    const firstLine = same[0]
    const lastLine = same[same.length - 1]
    if (!firstLine || !lastLine) return
    setAnchor({ key: firstLine.key, col: t.cols[0]!.id })
    setCursor({ key: lastLine.key, col: t.cols[t.cols.length - 1]!.id })
  }

  const copy = (withCaptions: boolean) => {
    const t = block ? tables[block.table] : cursor ? tables[items[index.get(cursor.key) ?? -1]?.table ?? -1] : undefined
    if (!t) return
    const keys = block ? block.keys : cursor ? [cursor.key] : []
    const cols = block ? block.cols : t.cols.filter((c) => c.id === cursor?.col)
    const rows: Node<T>[] = []
    for (const k of keys) {
      const it = items[index.get(k) ?? -1]
      if (it?.kind === 'row') rows.push(it.row)
    }
    if (!copyText(blockText(cols, rows, (n, i) => t.value(n, cols[i]!), withCaptions))) toast.push({ tone: 'warn', title: 'Copy did not work', body: 'This browser blocked the clipboard.' })
  }

  /** Esc: a block goes back to the cursor alone; true when there was one to clear. */
  const clear = () => {
    if (!anchor) return false
    setAnchor(null)
    return true
  }

  return {
    index,
    cursor,
    setCursor,
    focused,
    setFocused,
    onMove,
    onPick,
    selected: block?.keySet ?? NONE,
    block,
    stats,
    selectAll,
    copy,
    clear,
  }
}
