// The one connection of a tab for live figures and alerts. It is open while somebody is signed in, comes back by itself,
// and asks for the book only while a page shows it.
import { createStore, type Store } from '@/lib/store'
import type { Alert, LiveMessage } from '@/lib/server/types'
import { Book, EMPTY, type Picture } from './book'
import { InOrder } from './inOrder'

/** The server says something every five seconds. */
export const SILENT_MS = 15_000
const FIRST_RETRY_MS = 500
const LAST_RETRY_MS = 15_000
/** Whoever goes from one page of positions to another does not load everything again. */
export const KEEPS_BOOK_MS = 30_000

export type Link = {
  isOpen: boolean
  /** why the figures stand still, in words */
  problem: string | null
}

type Outside = {
  connect: () => WebSocket
  /** the connection was refused or cut: is anybody still signed in? */
  check: () => void
  /** the server ended the session */
  signedOut: () => void
  /** runs it before the next drawing of the page */
  soon: (draw: () => void) => void
}

export class LiveConnection {
  readonly link: Store<Link> = createStore<Link>({ isOpen: false, problem: null })
  readonly alerts: Store<readonly Alert[] | null> = createStore<readonly Alert[] | null>(null)
  readonly picture: Store<Picture> = createStore<Picture>(EMPTY)
  private readonly book = new Book()
  private socket: WebSocket | null = null
  private isWanted = false
  private readers = 0
  private wantsBook = false
  private isDrawing = false
  private delay = FIRST_RETRY_MS
  private retry: ReturnType<typeof setTimeout> | undefined
  private silence: ReturnType<typeof setTimeout> | undefined
  private release: ReturnType<typeof setTimeout> | undefined

  constructor(private readonly outside: Outside) {}

  start(): void {
    if (this.isWanted) return
    this.isWanted = true
    this.delay = FIRST_RETRY_MS
    this.open()
  }

  /** Forgets everything: the next user may see other clients. */
  stop(): void {
    this.isWanted = false
    clearTimeout(this.retry)
    this.drop()
    this.link.set({ isOpen: false, problem: null })
    this.alerts.set(null)
    this.forgetBook()
  }

  /** A page shows the book for as long as it has not called the answer. */
  readBook(): () => void {
    clearTimeout(this.release)
    this.readers += 1
    this.want(true)
    return () => {
      this.readers -= 1
      if (this.readers === 0) this.release = setTimeout(() => this.want(false), KEEPS_BOOK_MS)
    }
  }

  private want(book: boolean): void {
    if (this.wantsBook === book) return
    this.wantsBook = book
    if (!book) this.forgetBook()
    if (this.link.get().isOpen) this.sayWants()
  }

  private sayWants(): void {
    this.socket?.send(JSON.stringify({ book: this.wantsBook }))
  }

  private forgetBook(): void {
    this.book.clear()
    this.picture.set(EMPTY)
  }

  private open(): void {
    const socket = this.outside.connect()
    this.socket = socket
    // what an earlier connection still has to say is of no interest
    const ifCurrent =
      <T extends unknown[]>(run: (...of: T) => void) =>
      (...of: T) => {
        if (this.socket === socket) run(...of)
      }
    socket.onopen = ifCurrent(() => {
      this.delay = FIRST_RETRY_MS
      this.link.set({ isOpen: true, problem: null })
      if (this.wantsBook) this.sayWants()
      this.listen()
    })
    const messages = new InOrder(
      ifCurrent((text: string) => this.hear(JSON.parse(text) as LiveMessage)),
      ifCurrent(() => this.lost()),
    )
    socket.onmessage = ifCurrent(({ data }: MessageEvent<string | Blob>) => {
      this.listen()
      messages.take(data)
    })
    socket.onclose = ifCurrent(() => this.lost())
    this.listen()
  }

  /** A connection that says nothing for too long is dead, even if nobody closed it. */
  private listen(): void {
    clearTimeout(this.silence)
    this.silence = setTimeout(() => this.lost(), SILENT_MS)
  }

  private drop(): void {
    clearTimeout(this.silence)
    const socket = this.socket
    this.socket = null
    socket?.close()
  }

  private lost(): void {
    this.drop()
    this.link.set({ isOpen: false, problem: 'The connection to the server is lost' })
    this.outside.check()
    this.retry = setTimeout(() => {
      if (this.isWanted) this.open()
    }, this.delay)
    this.delay = Math.min(this.delay * 2, LAST_RETRY_MS)
  }

  private hear(message: LiveMessage): void {
    switch (message.type) {
      case 'book':
        if (!this.wantsBook) return
        this.book.take(message)
        this.draw()
        return
      case 'alerts':
        this.alerts.set(message.open)
        return
      case 'problem':
        this.link.set({ isOpen: true, problem: message.message })
        return
      case 'signed_out':
        this.outside.signedOut()
        return
      case 'alive':
    }
  }

  /** Messages that come together are drawn together. */
  private draw(): void {
    if (this.isDrawing) return
    this.isDrawing = true
    this.outside.soon(() => {
      this.isDrawing = false
      this.picture.set(this.book.picture())
    })
  }
}
