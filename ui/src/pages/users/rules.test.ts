import { describe, expect, it } from 'vitest'
import { roleLines } from '@/lib/server/samples.gen'
import { clientsShown, codeLines, inCodes, parseCodes, passwordProblem, passwordProblems, sameCodes, seesAllClients, unknownCodes, userState } from './rules'

describe('the password rule', () => {
  it('asks for eight characters, counted as people count them', () => {
    expect(passwordProblem('Ab1!xyz')).toMatch('at least 8')
    expect(passwordProblem('Ab1!xyzw')).toBeNull()
    expect(passwordProblem('Ab1xyz\u{1F600}')).toMatch('at least 8')
    expect(passwordProblem(`Ab1${'x'.repeat(254)}`)).toMatch('at most 256')
  })
  it('asks for three of the four kinds', () => {
    for (const wrong of ['abcdefgh', 'abcdEFGH', '12345678!']) expect(passwordProblem(wrong)).toMatch('three of these')
    for (const right of ['abcdEFG1', 'abcdefg1 ', 'abcdÉFG!']) expect(passwordProblem(right)).toBeNull()
  })
  it('compares the second box with the first', () => {
    expect(passwordProblems('abcdEFG1', 'abcdEFG1')).toEqual({ password: null, again: null })
    expect(passwordProblems('abcdEFG1', 'abcdEFG2').again).toBe('The two passwords differ')
  })
})

describe('the state of a user', () => {
  const now = Date.parse('2030-01-01T10:00:00Z')
  it('is Disabled before Locked, and Active once a lock has run out', () => {
    expect(userState({ is_disabled: true, locked_until: '2030-01-01T11:00:00Z' }, now)).toBe('disabled')
    expect(userState({ is_disabled: false, locked_until: '2030-01-01T11:00:00Z' }, now)).toBe('locked')
    expect(userState({ is_disabled: false, locked_until: '2030-01-01T09:00:00Z' }, now)).toBe('active')
    expect(userState({ is_disabled: false, locked_until: null }, now)).toBe('active')
  })
})

describe('the clients of a user', () => {
  it('are All for a role that sees every client, else a number, marked when it is none', () => {
    expect(clientsShown({ role: 'risk_manager', clients: 0 }, roleLines)).toEqual({ value: null, text: 'All', isEmpty: false })
    expect(clientsShown({ role: 'trader', clients: 1250 }, roleLines)).toEqual({ value: 1250, text: '1,250', isEmpty: false })
    expect(clientsShown({ role: 'trader', clients: 0 }, roleLines).isEmpty).toBe(true)
  })
  it('are needed for a role that is not in the list', () => {
    expect(seesAllClients('something', roleLines)).toBe(false)
  })
  it('are counted in words', () => {
    expect(inCodes(1)).toBe('1 client code')
    expect(inCodes(4250)).toBe('4,250 client codes')
  })
})

describe('the tab Client codes', () => {
  const clients = [
    { code: 'A1', name: 'First Client' },
    { code: 'B2', name: 'Second Client' },
    { code: 'C3', name: 'Third Person' },
  ]
  it('reads a pasted list with any separator, in capitals, each code once', () => {
    expect(parseCodes('ab12, CD34\nef56\r\n\tAB12  ,, gh78;x9')).toEqual(['AB12', 'CD34', 'EF56', 'GH78', 'X9'])
    expect(parseCodes('  \n , ')).toEqual([])
  })
  it('lists the clients, then the ticked codes that no client has', () => {
    const { lines, matches } = codeLines(clients, new Set(['B2', 'Z9']), '', false, 10)
    expect(lines.map((l) => [l.code, l.ticked, l.name !== null])).toEqual([
      ['A1', false, true],
      ['B2', true, true],
      ['C3', false, true],
      ['Z9', true, false],
    ])
    expect(matches).toBe(4)
  })
  it('searches codes and names, and can show only the ticked ones', () => {
    const codes = (search: string, ticked: string[], only: boolean) => codeLines(clients, new Set(ticked), search, only, 10).lines.map((l) => l.code)
    expect(codes('client', [], false)).toEqual(['A1', 'B2'])
    expect(codes('c3', [], false)).toEqual(['C3'])
    expect(codes('', ['A1', 'Z9'], true)).toEqual(['A1', 'Z9'])
  })
  it('draws no more than the limit and says how many there are', () => {
    const { lines, matches } = codeLines(clients, new Set(), '', false, 2)
    expect([lines.length, matches]).toEqual([2, 3])
  })
  it('knows which codes no client has, and when nothing changed', () => {
    expect(unknownCodes(new Set(['Z9', 'A1', 'Y8']), clients)).toEqual(['Y8', 'Z9'])
    expect(sameCodes(new Set(['B2', 'A1']), ['A1', 'B2'])).toBe(true)
    expect(sameCodes(new Set(['A1']), ['A1', 'B2'])).toBe(false)
    expect(sameCodes(new Set(['A1', 'C3']), ['A1', 'B2'])).toBe(false)
  })
})
