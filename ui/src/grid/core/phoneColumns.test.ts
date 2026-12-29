import { describe, expect, it } from 'vitest'
import type { GridColumn } from './gridColumn'
import { joinColumns, resolveColumns, shownColumns } from './columns'
import { alsoNamedBy, phoneColumns, saidOf } from './phoneColumns'

type R = Record<string, string | number>
const word = (id: string, extra: Partial<GridColumn<R>> = {}): GridColumn<R> => ({ id, header: id, value: (r) => r[id] ?? null, ...extra })
const figure = (id: string, extra: Partial<GridColumn<R>> = {}): GridColumn<R> => word(id, { kind: 'number', ...extra })
const shown = (schema: GridColumn<R>[], layout: Parameters<typeof resolveColumns>[1] = {}) => joinColumns(shownColumns(resolveColumns(schema, layout)))
/** Columns as `id+joined`, the pinned ones in brackets. */
const said = (cols: ReturnType<typeof phoneColumns<R>>) =>
  cols.map((c) => {
    const t = [c.id, ...(c.joined ?? []).map((j) => j.id)].join('+')
    return c.pinned ? `[${t}]` : t
  })
const none = () => false

// the client's code with its name joined by the schema, and the contract: both pinned
const positions = [word('client', { frozen: true }), word('name', { joinWith: 'client' }), word('pan'), word('scrip', { frozen: true }), figure('mtm'), word('segment'), figure('qty')]

describe('the columns of a table on a phone', () => {
  it('stand as the wide screen has them: each pinned column a cell of its own, with only the columns joined into it', () => {
    expect(said(phoneColumns(shown(positions), none))).toEqual(['[client+name]', '[scrip]', 'pan', 'mtm', 'segment', 'qty'])
  })

  it('keep the order the user gave the table, words before figures too', () => {
    const cols = shown(positions, { order: ['client', 'name', 'scrip', 'pan', 'segment', 'qty', 'mtm'] })
    expect(said(phoneColumns(cols, none))).toEqual(['[client+name]', '[scrip]', 'pan', 'segment', 'qty', 'mtm'])
  })

  it('leave out what the lines above say, a cell whose own column they say with what is joined into it', () => {
    expect(said(phoneColumns(shown(positions), (c) => c.id === 'client' || c.id === 'pan'))).toEqual(['[scrip]', 'mtm', 'segment', 'qty'])
  })

  it('keep a level’s counts where the layout has them, and a figure it pins pinned', () => {
    const level = [word('key', { frozen: true }), figure('count'), word('pan'), figure('mark_shortfall'), figure('mtm', { frozen: true }), figure('margin')]
    expect(said(phoneColumns(shown(level), none))).toEqual(['[key]', '[mtm]', 'count', 'pan', 'mark_shortfall', 'margin'])
  })

  it('draw a name the layout does not join in a cell of its own, and one the layout joins in its host’s', () => {
    const free = [word('client', { frozen: true }), word('name'), word('scrip', { frozen: true }), figure('mtm')]
    expect(said(phoneColumns(shown(free), none))).toEqual(['[client]', '[scrip]', 'name', 'mtm'])
    // pinned after the client's code and joined: the cell before it is its host
    const joined = shown(free, { order: ['client', 'name', 'scrip', 'mtm'], columns: [{ id: 'name', pinned: true, join: true }] })
    expect(said(phoneColumns(joined, none))).toEqual(['[client+name]', '[scrip]', 'mtm'])
  })

  it('pin the first words when the layout pins nothing, or the first column when there are none', () => {
    expect(said(phoneColumns(shown([figure('qty'), word('scrip'), word('segment')]), none))).toEqual(['[scrip]', 'qty', 'segment'])
    expect(said(phoneColumns(shown([figure('qty'), figure('mtm')]), none))).toEqual(['[qty]', 'mtm'])
    // the layout unpinned what the screen pins: only the first words stay at the left
    const unpinned = shown(positions, { columns: [{ id: 'client', pinned: false }, { id: 'scrip', pinned: false }] })
    expect(said(phoneColumns(unpinned, none))).toEqual(['[client+name]', 'pan', 'scrip', 'mtm', 'segment', 'qty'])
    // every column said above: the table still shows its own
    expect(said(phoneColumns(shown([word('client', { frozen: true })]), () => true))).toEqual(['[client]'])
    expect(phoneColumns([], none)).toEqual([])
  })

  it('keep the pinned columns ahead of the rest', () => {
    // a column joined to a host it may not join keeps a cell of its own after the others
    const lone = shown([word('act', { locked: 'end' }), word('client'), word('note', { frozen: true, joinWith: 'act' }), figure('mtm')])
    expect(said(phoneColumns(lone, none))).toEqual(['[note]', 'client', 'mtm', 'act'])
  })
})

describe('the pinned cell', () => {
  it('says what there is, once', () => {
    expect(saidOf(['C130', 'NIFTY EQ', 'MR. SHAH'], '—')).toEqual([0, 1, 2])
    expect(saidOf(['', '—', 'NIFTY EQ', 'NIFTY EQ'], '—')).toEqual([2])
    expect(saidOf([], '—')).toEqual([])
  })
})

describe('what else a level is called on a phone', () => {
  const ids = (cols: readonly { id: string }[][]) => cols.map((l) => l.map((c) => c.id))
  const plain = [word('client', { frozen: true }), word('name'), word('scrip', { frozen: true }), figure('mtm')]
  const of = (schema: GridColumn<R>[], layout: Parameters<typeof resolveColumns>[1] = {}) => {
    const all = resolveColumns(schema, layout)
    return alsoNamedBy(['client', 'scrip'], joinColumns(shownColumns(all)), all)
  }

  it('is the name the layout joins into the client’s cell, so the client’s line says it and the rows leave it out', () => {
    // the name pinned right after the code and joined to it: one cell, as on a wide screen
    const layout = { order: ['client', 'name', 'scrip', 'mtm'], columns: [{ id: 'name', pinned: true, join: true }] }
    expect(ids(of(plain, layout))).toEqual([['name'], []])
    expect(said(phoneColumns(shown(plain, layout), (c) => c.id === 'client'))).toEqual(['[scrip]', 'mtm'])
  })

  it('is the name the screen joins to the client, also while the client’s cell is hidden', () => {
    expect(ids(of(positions))).toEqual([['name'], []])
    expect(ids(of(positions, { columns: [{ id: 'client', visible: false }] }))).toEqual([['name'], []])
  })

  it('is nothing once the layout unlinks the name: it is a column of its own on both screens', () => {
    expect(ids(of(positions, { columns: [{ id: 'name', join: false }] }))).toEqual([[], []])
    expect(ids(of(plain))).toEqual([[], []])
  })
})
