// A grid's layout saves: a change waits a moment for the next one (one wait per tab), then goes into its layout; opening
// another tab or closing the page saves what waits at once, so a change is never dropped. The built-in tab's first save
// makes the user's first layout; a later save of the built-in tab waits for it and goes into that layout.
import type { Layout } from '@/lib/server/types'
import type { Drafts } from './core/drafts'
import type { SheetBody } from './core/sheet'
import { BUILT_IN_KEY, tabKey } from './core/tabsPref'

/** A tab: its layout's id, null for the built-in tab. */
type TabId = number | null

const SAVE_DELAY_MS = 800

const without = (drafts: Drafts, k: string): Drafts => {
  const out = new Map(drafts)
  out.delete(k)
  return out
}

/** What the saves do outside themselves: the hook's server calls and its waiting changes, read when they run. */
export type SaveIo = {
  /** a new layout of the user's, opened (the built-in tab's first save); rejects when the server refuses it */
  create: (name: string, body: SheetBody) => Promise<Layout<SheetBody>>
  /** a stored layout's new look; false when it was not taken (the server refused it, said; the layout is gone) */
  update: (id: number, body: SheetBody) => Promise<boolean>
  /** the name the built-in tab's first save gives its layout */
  firstName: () => string
  /** the waiting changes, by tab key */
  setDrafts: (f: (prev: Drafts) => Drafts) => void
  /** a refused first save, said */
  failed: (what: string, e: unknown) => void
  /** whether the server refused a tab's last save (it stays marked, with Save, until a save goes through) */
  refused: (tab: TabId, on: boolean) => void
  /** the built-in tab's first save made layout `id`: a change named on the built-in tab before it goes there since */
  made: (id: number) => void
}

/**
 * A grid's layout saves. A change waits a moment for the next one (one wait per tab), then goes into its layout; opening
 * another tab or closing the page saves what waits at once, so a change is never dropped. The built-in tab's first save
 * makes the user's first layout: until the server has made it, a later save of the built-in tab waits for it and goes
 * into that layout, never into a second one.
 */
export class LayoutSaves {
  readonly #io: SaveIo
  readonly #delay: number
  readonly #waiting = new Map<string, { timer: ReturnType<typeof setTimeout>; next: SheetBody; tab: TabId }>()
  #first: Promise<Layout<SheetBody> | null> | null = null
  #closed = false

  constructor(io: SaveIo, delay = SAVE_DELAY_MS) {
    this.#io = io
    this.#delay = delay
  }

  /** Saves `next`, tab `tab`'s change, a moment from now (what waited for that tab is replaced). */
  later(next: SheetBody, tab: TabId) {
    this.cancel(tab)
    if (this.#closed) return this.store(next, tab)
    const k = tabKey(tab)
    const timer = setTimeout(() => {
      this.#waiting.delete(k)
      this.store(next, tab)
    }, this.#delay)
    this.#waiting.set(k, { timer, next, tab })
  }

  /** Drops what waits for a tab (Discard, a name that takes the change with it, a deleted layout). */
  cancel(tab: TabId) {
    const k = tabKey(tab)
    const w = this.#waiting.get(k)
    if (w) clearTimeout(w.timer)
    this.#waiting.delete(k)
  }

  /** Saves everything that waits, now (another tab opens, the page closes). */
  flush() {
    const waiting = [...this.#waiting.values()]
    for (const w of waiting) clearTimeout(w.timer)
    this.#waiting.clear()
    for (const w of waiting) this.store(w.next, w.tab)
  }

  /** The page is shown: changes wait for their moment. Gives what runs as it closes: everything waiting is saved at once. */
  open(): () => void {
    this.#closed = false
    return () => {
      this.#closed = true
      this.flush()
    }
  }

  /** Stores a tab's change now: into its layout, or (the built-in tab) as the user's first layout. */
  store(next: SheetBody, tab: TabId) {
    if (tab !== null) {
      void this.#io.update(tab, next).then((ok) => {
        this.#io.refused(tab, !ok)
        if (ok) this.#done(tab, next)
      })
      return
    }
    const first = this.#first
    if (first) void first.then((made) => made && this.store(next, made.id))
    else void this.first(this.#io.firstName(), next, 'Layout not saved')
  }

  /**
   * The built-in tab becomes the user's first layout, named `name`, with the look `body`. A change the built-in tab took
   * meanwhile moves to the new layout, with its wait; when the server refuses, that is said and the change stays on the
   * built-in tab.
   */
  first(name: string, body: SheetBody, refused: string): Promise<Layout<SheetBody> | null> {
    const made = this.#io.create(name, body).then(
      (l) => {
        this.#io.made(l.id)
        this.#io.refused(null, false)
        this.#moved(l.id, body)
        return l
      },
      (e: unknown) => {
        this.#io.failed(refused, e)
        this.#io.refused(null, true)
        return null
      },
    )
    this.#first = made
    void made.then(() => {
      if (this.#first === made) this.#first = null
    })
    return made
  }

  /** The built-in tab's first save while it is on its way (null: none). */
  get pendingFirst(): Promise<Layout<SheetBody> | null> | null {
    return this.#first
  }

  /** After the first save: the change it saved leaves the built-in tab, a later one moves to the new layout. */
  #moved(id: number, saved: SheetBody) {
    this.#io.setDrafts((prev) => {
      const later = prev.get(BUILT_IN_KEY)
      if (!later) return prev
      const out = new Map(prev)
      out.delete(BUILT_IN_KEY)
      if (later !== saved) out.set(tabKey(id), later)
      return out
    })
    const w = this.#waiting.get(BUILT_IN_KEY)
    if (w) {
      this.cancel(null)
      this.later(w.next, id)
    }
  }

  /** A save went through: the change leaves its tab, unless the user changed more meanwhile. */
  #done(tab: number, next: SheetBody) {
    const k = tabKey(tab)
    this.#io.setDrafts((prev) => (prev.get(k) === next ? without(prev, k) : prev))
  }
}
