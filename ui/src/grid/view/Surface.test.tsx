import { isValidElement, type ComponentProps, type ReactElement, type ReactNode } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import type { GridColumn } from '@/grid/core/gridColumn'
import type { BandItem } from '../core/bands'
import { resolveColumns } from '../core/columns'
import type { Node } from '../core/modes'
import { wideSizes } from '../core/sizes'
import type { ColumnActions } from './columnActions'
import { HeaderLane } from './HeaderLane'
import { Line } from './Line'
import { Surface, type SurfaceProps } from './Surface'
import { rowsTableView } from './tableView'

type R = { client: string; scrip: string; mtm: number }
const rows: R[] = [
  { client: 'C1', scrip: 'NIFTY', mtm: 10 },
  { client: 'C1', scrip: 'BANKNIFTY', mtm: 2.5 },
]
const schema: GridColumn<R>[] = [
  { id: 'client', header: 'Client', width: 100, frozen: true, value: (r) => r.client },
  { id: 'scrip', header: 'Scrip', width: 100, value: (r) => r.scrip },
  { id: 'mtm', header: 'MTM', kind: 'number', width: 120, value: (r) => r.mtm },
]
const tables = [rowsTableView<R>(0, 'rows', resolveColumns(schema, {}), undefined), rowsTableView<R>(1, 'rows', resolveColumns(schema, {}), undefined)]
const at = (row: R, i: number): Node<R> => ({ row, i })
// a row of the top table open on a band (title, header, two rows, totals), then another row
const items: BandItem<Node<R>>[] = [
  { kind: 'row', key: 'C1', table: 0, depth: 0, band: -1, row: at(rows[0]!, 0), open: true, canOpen: true },
  { kind: 'title', key: 'C1\u0002title', table: 1, depth: 1, band: 1, owner: 0, end: 5, text: 'Positions of C1' },
  { kind: 'head', key: 'C1\u0002head', table: 1, depth: 1, band: 1 },
  { kind: 'row', key: 'C1\u0002a', table: 1, depth: 1, band: 1, row: at(rows[0]!, 0), open: false, canOpen: false },
  { kind: 'row', key: 'C1\u0002b', table: 1, depth: 1, band: 1, row: at(rows[1]!, 1), open: false, canOpen: false },
  { kind: 'foot', key: 'C1\u0002foot', table: 1, depth: 1, band: 1, rows: rows.map(at) },
  { kind: 'row', key: 'C2', table: 0, depth: 0, band: -1, row: at(rows[1]!, 1), open: false, canOpen: true },
]
const none = () => undefined
const props: SurfaceProps<R> = {
  gid: 'test',
  label: 'Client portfolio',
  items,
  index: new Map(items.map((it, i) => [it.key, i])),
  tables,
  ranges: [undefined, undefined],
  headTable: 0,
  sizes: wideSizes(28, 2),
  foot: [{ id: 'totals', label: 'Total, 2 rows', values: { mtm: 12.5 } }],
  footOf: none,
  markOf: none,
  flash: none,
  cursor: null,
  selected: new Set(),
  styleText: '',
  actions: new Proxy({}, { get: () => none }) as ColumnActions,
  onMove: () => null,
  onPick: none,
  onToggle: none,
  onActivate: none,
  onSelectAll: none,
  onCopy: none,
  onEscape: () => false,
  onFocusChange: none,
  onEnter: none,
  exportUnder: { own: () => null, run: none },
}

/** Every element of the tree whose type is `type` (the tree a component returned, not drawn). */
function elementsOf<P>(node: ReactNode, type: unknown): ReactElement<P>[] {
  const out: ReactElement<P>[] = []
  const walk = (n: ReactNode) => {
    if (Array.isArray(n)) return n.forEach(walk)
    if (!isValidElement<{ children?: ReactNode }>(n)) return
    if (n.type === type) out.push(n as ReactElement<P>)
    walk(n.props.children)
  }
  walk(node)
  return out
}

describe('the scroller', () => {
  it('is a treegrid of rows: the captions, the list’s lines, then the totals', () => {
    const html = renderToStaticMarkup(<Surface {...props} />)
    // the header, seven lines, the totals
    expect(html).toContain('aria-rowcount="9"')
    const headRow = html.indexOf('role="row" aria-rowindex="1"')
    const firstCaption = html.indexOf('role="columnheader"')
    expect(headRow).toBeGreaterThan(-1)
    expect(firstCaption).toBeGreaterThan(headRow)
    // no other row starts between the header row and its first caption
    expect(html.slice(headRow + 1, firstCaption)).not.toContain('role="row"')
    expect(html).toContain('role="row" aria-rowindex="9"')
  })

  it('hands every sub-table’s header the grid header’s own Down and caption reveal', () => {
    let tree: ReactNode = null
    function Probe() {
      tree = Surface(props)
      return null
    }
    renderToStaticMarkup(<Probe />)
    const own = elementsOf<ComponentProps<typeof HeaderLane>>(tree, HeaderLane)[0]
    const bandHead = elementsOf<ComponentProps<typeof Line<R>>>(tree, Line).find((l) => l.props.item.kind === 'head')
    expect(own?.props.onLeave).toBeTypeOf('function')
    expect(own?.props.onReveal).toBeTypeOf('function')
    expect(bandHead?.props.onHeadLeave).toBe(own?.props.onLeave)
    expect(bandHead?.props.onHeadReveal).toBe(own?.props.onReveal)
  })
})
