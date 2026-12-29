import { describe, expect, it } from 'vitest'
import { dayLoad } from '@/lib/server/samples.gen'
import type { LoadRequest } from '@/lib/server/types'
import { isOpen, isUnderWay, lasted, OUTCOME, requestInWords } from './rules'

const REQUEST: LoadRequest = { asked_at: '2026-12-29T03:00:00Z', is_doubtful: false, started_at: null, ended_at: null, answer: null }

describe('a wish to load', () => {
  it('is under way until it has an answer', () => {
    expect(isUnderWay(null)).toBe(false)
    expect(isUnderWay(REQUEST)).toBe(true)
    expect(isUnderWay({ ...REQUEST, ended_at: '2026-12-29T03:01:00Z', answer: 'loaded: Funds' })).toBe(false)
  })

  it('says what became of it', () => {
    expect(requestInWords(REQUEST)).toBe('Asked at 08:30:00 IST. The server begins within seconds.')
    expect(requestInWords({ ...REQUEST, started_at: REQUEST.asked_at, is_doubtful: true })).toBe('Asked at 08:30:00 IST, with refused files. The files are being loaded.')
    expect(requestInWords({ ...REQUEST, answer: 'loaded: Funds' })).toBe('Asked at 08:30:00 IST. Loaded: Funds.')
  })
})

it('a file is open while nothing of it is in use', () => {
  const open = dayLoad.standing.files.filter(isOpen).map((f) => OUTCOME[f.outcome].name)
  expect(open).toEqual(['Refused', 'Not there', 'Waits'])
})

it('says how long a run took', () => {
  expect(lasted('2026-12-29T03:00:00Z', '2026-12-29T03:00:12.3Z')).toBe('12 s')
  expect(lasted('2026-12-29T03:00:00Z', '2026-12-29T03:03:05Z')).toBe('3 min 5 s')
})
