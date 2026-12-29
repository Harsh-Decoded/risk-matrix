// The lists of contracts that a user watches. Each is a preference of its own, so it follows the user to every browser.
import { useMemo } from 'react'
import { useQueryClient, type QueryClient } from '@tanstack/react-query'
import { prefsNow, usePrefs, writePref, type Prefs } from './prefs'
import { toast } from './toast'

/** A contract has the same number on every day. Its name stands here for the day when it is gone. */
export type Watched = { id: number; name: string; segment: string }
export type WatchList = { key: string; name: string; contracts: readonly Watched[] }

const KEY = 'market-watch.'
const FIRST_NAME = 'My list'
/** So that a list fits into one preference, and its prices into one question. */
export const WATCHED_AT_MOST = 100

const isWatched = (v: unknown): v is Watched => {
  const { id, name, segment } = (v ?? {}) as Partial<Watched>
  return typeof id === 'number' && typeof name === 'string' && typeof segment === 'string'
}

const numberOf = (list: WatchList) => Number(list.key.slice(KEY.length))

/** The oldest first. */
export function watchListsIn(prefs: Prefs | undefined): WatchList[] {
  const lists = Object.entries(prefs ?? {}).flatMap(([key, value]): WatchList[] => {
    if (!/^\d+$/.test(key.startsWith(KEY) ? key.slice(KEY.length) : '')) return []
    const { name, contracts } = (value ?? {}) as Partial<WatchList>
    return typeof name === 'string' && Array.isArray(contracts) ? [{ key, name, contracts: contracts.filter(isWatched) }] : []
  })
  return lists.sort((a, b) => numberOf(a) - numberOf(b))
}

export const newList = (lists: readonly WatchList[], name = FIRST_NAME): WatchList => ({
  key: `${KEY}${Math.max(0, ...lists.map(numberOf)) + 1}`,
  name,
  contracts: [],
})

export const holds = (list: WatchList, id: number) => list.contracts.some((c) => c.id === id)
export const isFull = (list: WatchList) => list.contracts.length >= WATCHED_AT_MOST

export const withContract = (list: WatchList, { id, name, segment }: Watched): WatchList =>
  holds(list, id) || isFull(list) ? list : { ...list, contracts: [...list.contracts, { id, name, segment }] }
export const withoutContract = (list: WatchList, id: number): WatchList => ({ ...list, contracts: list.contracts.filter((c) => c.id !== id) })
/** Puts a contract in, or takes it out again. */
export const toggled = (list: WatchList, contract: Watched): WatchList => (holds(list, contract.id) ? withoutContract(list, contract.id) : withContract(list, contract))

/**
 * Changes a list as it stands at this moment, not as a page has drawn it: two quick picks come between two drawings, and
 * the second must not undo the first. Says whether it is saved.
 */
export function changeList(client: QueryClient, list: WatchList, change: (now: WatchList) => WatchList): Promise<boolean> {
  const { name, contracts } = change(watchListsIn(prefsNow(client)).find((l) => l.key === list.key) ?? list)
  return writePref(client, list.key, { name, contracts })
}

export function useWatchLists() {
  const client = useQueryClient()
  const { data, isPending, error, refetch } = usePrefs()
  const lists = useMemo(() => watchListsIn(data), [data])
  const told = async (list: WatchList, write: Promise<boolean>) => {
    const isSaved = await write
    if (!isSaved) toast.push({ tone: 'bad', title: `${list.name} was not saved`, body: 'The list is again as it was before.' })
    return isSaved
  }
  return {
    lists,
    /** false until the lists are known: a new one would take the place of one that nobody has seen */
    isKnown: data !== undefined,
    isPending,
    error,
    retry: () => void refetch(),
    add: (list: WatchList) => told(list, changeList(client, list, () => list)),
    /** Says whether it is saved. A failure has been told already. */
    change: (list: WatchList, change: (now: WatchList) => WatchList) => told(list, changeList(client, list, change)),
    remove: (list: WatchList) => told(list, writePref(client, list.key, null)),
  }
}
