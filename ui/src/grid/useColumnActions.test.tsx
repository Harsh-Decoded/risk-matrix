import { renderToStaticMarkup } from 'react-dom/server'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { GridColumn } from '@/grid/core/gridColumn'
import { joinColumns, resolveColumns, shownColumns, type Col } from './core/columns'
import { phoneColumns } from './core/phoneColumns'
import { defaultSheet, ROWS_TABLE, tableLayout, type SheetBody, type TableLayout } from './core/sheet'
import type { NamedTab } from './core/tabsPref'
import { useColumnActions } from './useColumnActions'
import type { ColumnActions } from './view/columnActions'
import { NO_STYLES, rowsTableView, type TableView } from './view/tableView'

type Toast = { title: string; secondary?: { label: string; onClick: () => void } }
const pushed: Toast[] = []
vi.mock('@/lib/toast', () => ({ toast: { push: (t: Toast) => void pushed.push(t) } }))

type R = { client: string; mtm: number }
const schema: GridColumn<R>[] = [
  { id: 'client', header: 'Client', value: (r) => r.client },
  { id: 'mtm', header: 'MTM', kind: 'number', value: (r) => r.mtm },
]
const tables = [rowsTableView<R>(0, 'rows', resolveColumns(schema, {}), undefined)]
/** Whether a change leaves MTM shown in the rows' table. */
const shownIn = (b: SheetBody) => tableLayout(b, 'rows').columns?.find((c) => c.id === 'mtm')?.visible

/** The actions as the grid builds them over `over` (the rows' table above), with a setBody that records each change. */
function actionsOver<X = R>(setBody: (f: (b: SheetBody) => SheetBody, tab?: NamedTab) => NamedTab | undefined, over: readonly TableView<X>[] = tables as unknown as TableView<X>[]): ColumnActions {
  let out: ColumnActions | undefined
  function Probe() {
    out = useColumnActions<X>({
      tables: over,
      setBody,
      widthsOf: () => new Map(),
      canGroup: new Set(),
      levels: [],
      onDrag: () => undefined,
      onLevels: () => undefined,
      lit: () => false,
      open: () => undefined,
      columns: () => undefined,
      formulas: () => undefined,
      format: () => undefined,
    } as unknown as Parameters<typeof useColumnActions<X>>[0])
    return null
  }
  renderToStaticMarkup(<Probe />)
  return out!
}

beforeEach(() => {
  pushed.length = 0
})

describe('hiding a column from its header', () => {
  it('Undo shows it again in the tab it was hidden in, though another tab is open when Undo is pressed', () => {
    const calls: { tab: NamedTab | undefined; body: SheetBody }[] = []
    // tab 7 is open when the column is hidden; tab 8 when Undo is pressed
    let open = 7
    const setBody = (f: (b: SheetBody) => SheetBody, tab?: NamedTab) => {
      calls.push({ tab, body: f(defaultSheet()) })
      return tab ?? { id: open, firsts: 0 }
    }
    const actions = actionsOver(setBody)
    actions.hide(0, 'mtm')
    expect(calls[0]?.tab).toBeUndefined()
    expect(shownIn(calls[0]!.body)).toBe(false)
    expect(pushed[0]?.secondary?.label).toBe('Undo')

    open = 8
    pushed[0]!.secondary!.onClick()
    expect(calls[1]?.tab).toEqual({ id: 7, firsts: 0 })
    expect(shownIn(calls[1]!.body)).toBe(true)
  })

  it('Undo still names the tab it was hidden in after that tab has gone: setBody, which finds no such tab, changes nothing', () => {
    const calls: (number | null | undefined)[] = []
    const actions = actionsOver((_f, tab) => {
      calls.push(tab?.id)
      return tab?.id === 7 ? undefined : { id: 7, firsts: 0 }
    })
    actions.hide(0, 'mtm')
    pushed[0]!.secondary!.onClick()
    expect(calls).toEqual([undefined, 7])
  })
})

describe('moving a column', () => {
  type P = Record<string, string | number>
  const word = (id: string, extra: Partial<GridColumn<P>> = {}): GridColumn<P> => ({ id, header: id, value: (r) => r[id] ?? null, ...extra })
  const positions = [word('client', { frozen: true }), word('name'), word('pan'), word('scrip', { frozen: true }), word('mtm', { kind: 'number' }), word('segment'), word('qty', { kind: 'number' })]
  /** The rows' table under `layout` on a wide screen. */
  const wide = (layout: TableLayout) => rowsTableView<P>(0, ROWS_TABLE, resolveColumns(positions, layout), undefined)
  /** The same table on a phone, the columns the levels above say (`said`) left out. */
  const phone = (layout: TableLayout, said: (c: Col<P>) => boolean = () => false) => {
    const all = resolveColumns(positions, layout)
    const candidates = phoneColumns(joinColumns(shownColumns(all)), said)
    return rowsTableView<P>(0, ROWS_TABLE, all, undefined, NO_STYLES, { candidates, cols: candidates })
  }
  /** The order the table's layout holds after `col` moves just before `before`. */
  function movedIn(t: TableView<P>, layout: TableLayout, col: string, before: string): string[] | undefined {
    let body: SheetBody | undefined
    actionsOver<P>(
      (f) => {
        body = f({ ...defaultSheet(), tables: { [ROWS_TABLE]: layout } })
        return { id: 0, firsts: 0 }
      },
      [t],
    ).move(0, col, before)
    return body && tableLayout(body, ROWS_TABLE).order
  }

  it('on a phone moves that one column in the layout the wide screen shows (Move up on Qty, the built-in layout)', () => {
    // the wide screen shows client, scrip, name, pan, mtm, segment, qty
    expect(movedIn(phone({}), {}, 'qty', 'segment')).toEqual(['client', 'scrip', 'name', 'pan', 'mtm', 'qty', 'segment'])
  })

  it('on a phone moves only that column while the levels above say some of the others', () => {
    const layout = { order: ['client', 'scrip', 'name', 'pan', 'segment', 'mtm', 'qty'] }
    const said = (c: Col<P>) => c.id === 'client' || c.id === 'name' || c.id === 'pan'
    expect(movedIn(phone(layout, said), layout, 'qty', 'mtm')).toEqual(['client', 'scrip', 'name', 'pan', 'segment', 'qty', 'mtm'])
  })

  it('stores the same order whichever screen moved it', () => {
    const layout = { order: ['client', 'scrip', 'name', 'pan', 'segment', 'mtm', 'qty'], columns: [{ id: 'segment', visible: false }] }
    for (const [col, before] of [['qty', 'pan'], ['name', 'client'], ['mtm', 'scrip']] as const) expect(movedIn(phone(layout, (c) => c.id === 'client'), layout, col, before)).toEqual(movedIn(wide(layout), layout, col, before))
  })
})
