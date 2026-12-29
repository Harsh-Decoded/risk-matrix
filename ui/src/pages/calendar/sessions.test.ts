import { expect, it } from 'vitest'
import { draftOf, lineOf, sessionInWords, sessionKey, sessionName } from './sessions'

const LINE = { date: '2026-11-08', segments: 'NSECM NSEFO', open: '18:00', close: '19:00', occasion: 'Diwali' }

it('a session goes into the form and comes back as it was', () => {
  expect(draftOf(LINE).segments).toEqual(['NSECM', 'NSEFO'])
  expect(lineOf(draftOf(LINE))).toEqual(LINE)
})

it('a session has a name, and a sentence that says all of it', () => {
  expect(sessionName(LINE)).toBe('the session on 08-Nov-2026')
  expect(sessionInWords(LINE)).toBe('Diwali on Sunday, 08-Nov-2026, 18:00 to 19:00: NSE cash, NSE F&O.')
})

it('sessions on one day are told apart by their segments', () => {
  expect(sessionKey(LINE)).not.toBe(sessionKey({ ...LINE, segments: 'MCX' }))
})
