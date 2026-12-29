import { QueryClient } from '@tanstack/react-query'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { changeList, newList, toggled, WATCHED_AT_MOST, watchListsIn, withContract, withoutContract, type Watched } from './watchLists'

const one: Watched = { id: 5, name: 'ABC 29 Dec future', segment: 'NSEFO' }

describe('the lists to watch', () => {
  it('stand among the preferences, the oldest first', () => {
    const prefs = {
      'grid.density': 'compact',
      'market-watch.10': { name: 'Tenth', contracts: [] },
      'market-watch.2': { name: 'Second', contracts: [one] },
    }
    expect(watchListsIn(prefs).map((l) => [l.key, l.name, l.contracts.length])).toEqual([
      ['market-watch.2', 'Second', 1],
      ['market-watch.10', 'Tenth', 0],
    ])
    expect(newList(watchListsIn(prefs), 'Next').key).toBe('market-watch.11')
  })
  it('leave out what is damaged', () => {
    expect(watchListsIn({ 'market-watch.1': 'x', 'market-watch.lists': { name: 'A', contracts: [] }, 'market-watch.3': null })).toEqual([])
    expect(watchListsIn({ 'market-watch.1': { name: 'A', contracts: [{ id: 'x' }, null, one] } })[0]?.contracts).toEqual([one])
    expect(watchListsIn(undefined)).toEqual([])
  })
})

afterEach(() => vi.unstubAllGlobals())

describe('a list', () => {
  it('has a contract once', () => {
    const list = withContract(withContract(newList([]), one), one)
    expect(list).toMatchObject({ key: 'market-watch.1', contracts: [one] })
    expect(withoutContract(list, 5).contracts).toEqual([])
  })
  it('keeps both of two picks made before a page is drawn again', async () => {
    vi.stubGlobal('fetch', () => Promise.resolve(new Response(null, { status: 204 })))
    const client = new QueryClient()
    client.setQueryData(['preferences'], {})
    const drawn = newList([])
    const two = { ...one, id: 6 }
    await Promise.all([changeList(client, drawn, (now) => toggled(now, one)), changeList(client, drawn, (now) => toggled(now, two))])
    expect(watchListsIn(client.getQueryData(['preferences']))[0]?.contracts).toEqual([one, two])
    await changeList(client, drawn, (now) => toggled(now, one))
    expect(watchListsIn(client.getQueryData(['preferences']))[0]?.contracts).toEqual([two])
  })
  it('is full at some point', () => {
    let list = newList([])
    for (let id = 0; id < WATCHED_AT_MOST + 5; id += 1) list = withContract(list, { ...one, id })
    expect(list.contracts).toHaveLength(WATCHED_AT_MOST)
  })
  it('fits into one preference, and that is at most 16 KB', () => {
    let list = newList([], 'A name of some length')
    for (let id = 0; id < WATCHED_AT_MOST; id += 1) list = withContract(list, { id: 1_000_000 + id, name: 'ABCDEFGHIJKLMNOPQRST 29 Dec 2026 call 123456.75 and more', segment: 'NSEFO' })
    expect(JSON.stringify(list).length).toBeLessThan(16 * 1024)
  })
})
