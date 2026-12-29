import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { LiveMessage } from '@/lib/server/types'
import { KEEPS_BOOK_MS, LiveConnection, SILENT_MS } from './connection'
import { whole } from './live.fixtures'

/** The browser's end of a connection, with the server's side in the hands of the test. */
class Wire {
  static all: Wire[] = []
  onopen: (() => void) | null = null
  onclose: (() => void) | null = null
  onmessage: ((event: { data: string }) => void) | null = null
  sent: string[] = []
  isClosed = false
  constructor() {
    Wire.all.push(this)
  }
  send(text: string) {
    this.sent.push(text)
  }
  close() {
    this.isClosed = true
  }
  says(message: LiveMessage) {
    this.onmessage?.({ data: JSON.stringify(message) })
  }
}
const wire = () => Wire.all[Wire.all.length - 1]!

/** Time passes while the server goes on saying that it is there. */
function pass(ms: number) {
  for (let left = ms; left > 0; left -= 5_000) {
    vi.advanceTimersByTime(Math.min(left, 5_000))
    wire().says({ type: 'alive' })
  }
}

const check = vi.fn<() => void>()
const signedOut = vi.fn<() => void>()
let draws: (() => void)[] = []
const drawAll = () => draws.splice(0).forEach((draw) => draw())

function connected() {
  const live = new LiveConnection({ connect: () => new Wire() as unknown as WebSocket, check, signedOut, soon: (draw) => draws.push(draw) })
  live.start()
  wire().onopen?.()
  return live
}

beforeEach(() => {
  vi.useFakeTimers()
  Wire.all = []
  draws = []
})
afterEach(() => {
  vi.useRealTimers()
  vi.clearAllMocks()
})

describe('the live connection', () => {
  it('asks for the book only while a page shows it', () => {
    const live = connected()
    expect(wire().sent).toEqual([])
    const leave = live.readBook()
    expect(wire().sent).toEqual(['{"book":true}'])
    wire().says(whole())
    drawAll()
    expect(live.picture.get().positions).toHaveLength(4)
    leave()
    // the next page of positions finds it still here
    const leaveNext = live.readBook()
    pass(KEEPS_BOOK_MS * 2)
    expect(live.picture.get().isKnown).toBe(true)
    leaveNext()
    pass(KEEPS_BOOK_MS)
    expect(wire().sent).toEqual(['{"book":true}', '{"book":false}'])
    expect(live.picture.get().isKnown).toBe(false)
  })

  it('draws once what comes together', () => {
    const live = connected()
    live.readBook()
    wire().says(whole())
    wire().says(whole())
    expect(draws).toHaveLength(1)
  })

  it('e2 tells that the connection is lost, keeps the last figures and comes back by itself, slower each time', () => {
    const live = connected()
    live.readBook()
    wire().says(whole())
    drawAll()
    wire().onclose?.()
    expect(live.link.get()).toEqual({ isOpen: false, problem: 'The connection to the server is lost' })
    expect(live.picture.get().positions).toHaveLength(4)
    expect(check).toHaveBeenCalledTimes(1)
    vi.advanceTimersByTime(500)
    expect(Wire.all).toHaveLength(2)
    wire().onclose?.()
    vi.advanceTimersByTime(999)
    expect(Wire.all).toHaveLength(2)
    vi.advanceTimersByTime(1)
    expect(Wire.all).toHaveLength(3)
    wire().onopen?.()
    expect(live.link.get()).toEqual({ isOpen: true, problem: null })
    expect(wire().sent).toEqual(['{"book":true}'])
  })

  it('e2 takes a silent connection for a lost one', () => {
    const live = connected()
    vi.advanceTimersByTime(SILENT_MS - 1)
    wire().says({ type: 'alive' })
    vi.advanceTimersByTime(SILENT_MS - 1)
    expect(live.link.get().isOpen).toBe(true)
    vi.advanceTimersByTime(1)
    expect(live.link.get().isOpen).toBe(false)
    expect(wire().isClosed).toBe(true)
  })

  it('e2 passes on why the figures stand still', () => {
    const live = connected()
    wire().says({ type: 'problem', message: 'The calculation program is not running' })
    expect(live.link.get().problem).toBe('The calculation program is not running')
    wire().says({ type: 'problem', message: null })
    expect(live.link.get().problem).toBeNull()
  })

  it('ends with the session and forgets what the user saw', () => {
    const live = connected()
    live.readBook()
    wire().says(whole())
    wire().says({ type: 'alerts', open: [] })
    drawAll()
    wire().says({ type: 'signed_out' })
    expect(signedOut).toHaveBeenCalledTimes(1)
    live.stop()
    expect([live.picture.get().isKnown, live.alerts.get(), wire().isClosed]).toEqual([false, null, true])
    vi.advanceTimersByTime(60_000)
    expect(Wire.all).toHaveLength(1)
  })
})
