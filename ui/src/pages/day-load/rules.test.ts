import { describe, expect, it } from 'vitest'
import { dayLoad, endings, openingCheck } from '@/lib/server/samples.gen'
import type { LoadRequest } from '@/lib/server/types'
import { isOpen, isUnderWay, lasted, notClosedInWords, openingInWords, OUTCOME, requestInWords, segmentsInWords } from './rules'

const REQUEST: LoadRequest = { asked_at: '2026-12-29T03:00:00Z', wish: 'load', started_at: null, ended_at: null, answer: null }

describe('a wish to load', () => {
  it('is under way until it has an answer', () => {
    expect(isUnderWay(null)).toBe(false)
    expect(isUnderWay(REQUEST)).toBe(true)
    expect(isUnderWay({ ...REQUEST, ended_at: '2026-12-29T03:01:00Z', answer: 'loaded: Funds' })).toBe(false)
  })

  it('says what became of it', () => {
    expect(requestInWords(REQUEST)).toBe('Asked at 08:30:00 IST. The server begins within seconds.')
    expect(requestInWords({ ...REQUEST, started_at: REQUEST.asked_at, wish: 'load_doubtful' })).toBe('Asked at 08:30:00 IST, with refused files. The files are being loaded.')
    expect(requestInWords({ ...REQUEST, started_at: REQUEST.asked_at, wish: 'open_from_own' })).toBe('Asked at 08:30:00 IST to open from our own positions. The day is being opened.')
    expect(requestInWords({ ...REQUEST, answer: 'loaded: Funds' })).toBe('Asked at 08:30:00 IST. Loaded: Funds.')
  })
})

it('a segment that is not closed is named beside the contracts that ended', () => {
  expect(notClosedInWords(endings.not_closed)).toBe('Nobody knows yet what ended in MCX: closing prices are missing, or the day was never loaded.')
})

it('a file is open while nothing of it is in use', () => {
  const open = dayLoad.standing.files.filter(isOpen).map((f) => OUTCOME[f.outcome].name)
  expect(open).toEqual(['Refused', 'Not there', 'Waits'])
})

describe('the opening of a day', () => {
  const nothing = { ...openingCheck, opened_by: null, compared: null, not_closed: [] }
  it('needs no words when the file is there and was compared', () => {
    expect(openingInWords(openingCheck)).toBeNull()
    expect(openingInWords({ ...openingCheck, compared: null })).toContain('nothing to compare')
  })
  it('says what stands in for the file of the broker', () => {
    expect(openingInWords({ ...nothing, opened_by: 'own' })).toContain('without the broker’s file')
    expect(openingInWords({ ...nothing, can_open_from_own: true })).toContain('can take its place')
    expect(openingInWords({ ...nothing, not_closed: openingCheck.not_closed })).toContain('cannot take its place, because these are not closed: MCX of 29-Dec-2026.')
  })
  it('names the segments by their day', () => {
    const of = (segment: string, day: string) => ({ segment, day })
    expect(segmentsInWords([of('NSECM', '2026-12-28'), of('NSEFO', '2026-12-28'), of('MCX', '2026-12-25')])).toBe('NSE cash, NSE F&O of 28-Dec-2026; MCX of 25-Dec-2026')
  })
})

it('says how long a run took', () => {
  expect(lasted('2026-12-29T03:00:00Z', '2026-12-29T03:00:12.3Z')).toBe('12 s')
  expect(lasted('2026-12-29T03:00:00Z', '2026-12-29T03:03:05Z')).toBe('3 min 5 s')
})
