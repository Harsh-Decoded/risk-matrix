import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Layout } from '@/lib/server/types'
import { defaultSheet, type SheetBody } from './core/sheet'
import { BUILT_IN_KEY, tabKey } from './core/tabsPref'
import { LayoutSaves, type SaveIo } from './layoutSaves'

const look = (money: NonNullable<SheetBody['money']>): SheetBody => ({ ...defaultSheet(), money })
const a = look('thousands')
const b = look('lakhs')
const layout = (id: number, body: SheetBody): Layout<SheetBody> => ({
  id,
  table: 'positions',
  name: `Layout ${id}`,
  owner: 'first.user',
  is_own: true,
  is_shared: false,
  is_for_everyone: false,
  body,
  updated_at: '',
  updated_by: '',
})

/** Promises settle (fake timers leave them alone). */
const settle = async () => {
  for (let i = 0; i < 10; i++) await Promise.resolve()
}

/** The saves over a server that records what it is sent (a new layout waits until the test answers), and the drafts. */
function rig() {
  let drafts: ReadonlyMap<string, SheetBody> = new Map()
  const creates: { name: string; body: SheetBody; answer: (l: Layout<SheetBody>) => void; refuse: (e: unknown) => void }[] = []
  const updates: [number, SheetBody][] = []
  const refused = new Set<number | null>()
  /** the layouts the built-in tab's first saves made */
  const made: number[] = []
  /** ids the server refuses to save into */
  const refuse = new Set<number>()
  const io: SaveIo = {
    create: (name, body) => new Promise((answer, refuse) => creates.push({ name, body, answer, refuse })),
    update: async (id, body) => {
      updates.push([id, body])
      return !refuse.has(id)
    },
    firstName: () => 'Layout 1',
    setDrafts: (f) => {
      drafts = f(drafts)
    },
    failed: vi.fn<SaveIo['failed']>(),
    refused: (tab, on) => void (on ? refused.add(tab) : refused.delete(tab)),
    made: (id) => void made.push(id),
  }
  const saves = new LayoutSaves(io, 800)
  /** A change on a tab as the grid makes one: shown at once (a draft), saved a moment later. */
  const change = (tab: number | null, next: SheetBody) => {
    drafts = new Map(drafts).set(tabKey(tab), next)
    saves.later(next, tab)
  }
  return { saves, io, creates, updates, change, drafts: () => drafts, refused, refuse, made }
}

beforeEach(() => {
  vi.useFakeTimers()
})
afterEach(() => {
  vi.useRealTimers()
})

describe('layout saves', () => {
  it('saves a change a moment after the last one, into the tab it was made on', async () => {
    const r = rig()
    r.change(7, a)
    await vi.advanceTimersByTimeAsync(500)
    r.change(7, b)
    await vi.advanceTimersByTimeAsync(799)
    expect(r.updates).toEqual([])
    await vi.advanceTimersByTimeAsync(1)
    expect(r.updates).toEqual([[7, b]])
    await settle()
    expect(r.drafts().size).toBe(0)
  })

  it('saves what waits at once when the page closes, instead of dropping it', async () => {
    const r = rig()
    const close = r.saves.open()
    r.change(7, a)
    r.change(8, b)
    close()
    expect(r.updates).toEqual([
      [7, a],
      [8, b],
    ])
    // a change that comes after the page closed is saved at once too
    r.saves.later(a, 9)
    expect(r.updates).toHaveLength(3)
    await vi.advanceTimersByTimeAsync(2000)
    expect(r.updates).toHaveLength(3)
  })

  it('saves what waits at once when another tab opens', async () => {
    const r = rig()
    r.change(7, a)
    r.saves.flush()
    expect(r.updates).toEqual([[7, a]])
    await vi.advanceTimersByTimeAsync(2000)
    expect(r.updates).toHaveLength(1)
  })

  it('does not save a change that was dropped', async () => {
    const r = rig()
    r.change(7, a)
    r.saves.cancel(7)
    await vi.advanceTimersByTimeAsync(2000)
    expect(r.updates).toEqual([])
  })
})

describe('the built-in tab’s first save', () => {
  it('makes one layout: a change made while it is on its way goes into that layout, not a second one', async () => {
    const r = rig()
    r.change(null, a)
    await vi.advanceTimersByTimeAsync(800)
    expect(r.creates).toHaveLength(1)
    // the next change's wait runs out before the server has answered the first
    r.change(null, b)
    await vi.advanceTimersByTimeAsync(800)
    expect(r.creates).toHaveLength(1)
    r.creates[0]!.answer(layout(5, a))
    await settle()
    expect(r.creates).toHaveLength(1)
    expect(r.updates).toEqual([[5, b]])
    expect(r.made).toEqual([5])
    expect(r.drafts().size).toBe(0)
  })

  it('moves a change still waiting when the layout is made to that layout, with its wait', async () => {
    const r = rig()
    r.change(null, a)
    await vi.advanceTimersByTimeAsync(800)
    r.change(null, b)
    r.creates[0]!.answer(layout(5, a))
    await settle()
    // the new layout shows the later change at once, and saves it when its wait is over
    expect(r.drafts().get('5')).toBe(b)
    expect(r.drafts().has(BUILT_IN_KEY)).toBe(false)
    expect(r.updates).toEqual([])
    await vi.advanceTimersByTimeAsync(800)
    expect(r.updates).toEqual([[5, b]])
    expect(r.creates).toHaveLength(1)
  })

  it('still saves a later change into the layout it makes when the page closes meanwhile', async () => {
    const r = rig()
    const close = r.saves.open()
    r.change(null, a)
    await vi.advanceTimersByTimeAsync(800)
    r.change(null, b)
    close()
    expect(r.creates).toHaveLength(1)
    r.creates[0]!.answer(layout(5, a))
    await settle()
    expect(r.updates).toEqual([[5, b]])
    expect(r.creates).toHaveLength(1)
  })

  it('is there to wait for while it is on its way (a name typed meanwhile goes to the layout it makes)', async () => {
    const r = rig()
    r.change(null, a)
    await vi.advanceTimersByTimeAsync(800)
    const first = r.saves.pendingFirst
    expect(first).not.toBeNull()
    r.creates[0]!.answer(layout(5, a))
    await expect(first).resolves.toMatchObject({ id: 5 })
    expect(r.saves.pendingFirst).toBeNull()
  })

  it('takes the name and look it is given, with the built-in tab’s waiting change', async () => {
    const r = rig()
    r.change(null, a)
    r.saves.cancel(null)
    void r.saves.first('Mine', a, 'Layout not renamed')
    expect(r.creates.map((c) => [c.name, c.body])).toEqual([['Mine', a]])
    r.creates[0]!.answer(layout(5, a))
    await settle()
    expect(r.drafts().size).toBe(0)
    await vi.advanceTimersByTimeAsync(2000)
    expect(r.creates).toHaveLength(1)
    expect(r.updates).toEqual([])
  })

  it('when refused, says so, keeps the change on the built-in tab and lets the next save try again', async () => {
    const r = rig()
    r.change(null, a)
    await vi.advanceTimersByTimeAsync(800)
    r.creates[0]!.refuse(new Error('Server down'))
    await settle()
    expect(r.io.failed).toHaveBeenCalledWith('Layout not saved', expect.any(Error))
    expect(r.drafts().get(BUILT_IN_KEY)).toBe(a)
    expect(r.saves.pendingFirst).toBeNull()
    r.change(null, b)
    await vi.advanceTimersByTimeAsync(800)
    expect(r.creates).toHaveLength(2)
  })
})

describe('a save the server refuses', () => {
  it('keeps the change and marks its tab until a later save goes through', async () => {
    const r = rig()
    r.refuse.add(7)
    r.change(7, a)
    await vi.advanceTimersByTimeAsync(800)
    await settle()
    expect(r.drafts().get(tabKey(7))).toBe(a)
    expect([...r.refused]).toEqual([7])
    r.refuse.delete(7)
    r.change(7, b)
    await vi.advanceTimersByTimeAsync(800)
    await settle()
    expect(r.drafts().size).toBe(0)
    expect(r.refused.size).toBe(0)
  })

  it('marks the built-in tab when its first save is refused, and unmarks it when one goes through', async () => {
    const r = rig()
    r.change(null, a)
    await vi.advanceTimersByTimeAsync(800)
    r.creates[0]!.refuse(new Error('server restarting'))
    await settle()
    expect([...r.refused]).toEqual([null])
    r.change(null, b)
    await vi.advanceTimersByTimeAsync(800)
    r.creates[1]!.answer(layout(100, b))
    await settle()
    expect(r.refused.size).toBe(0)
  })
})
