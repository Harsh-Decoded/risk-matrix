import { describe, expect, it } from 'vitest'
import type { ClientFields } from '@/lib/server/types'
import { clientFor, clientsByAccount, codesInWords, NEW_CLIENT, panToSend, refusedInWords, textOf, withTradeId } from './rules'

const client = (fields: Partial<ClientFields>): ClientFields => ({ ...NEW_CLIENT, ...fields })

describe('a trade ID that no client has', () => {
  it('becomes the code of the new client, unless a client has this code', () => {
    expect(clientFor('T9', [])).toMatchObject({ code: 'T9', trade_ids: 'T9', status: 'open' })
    expect(clientFor('t9', [client({ code: 'T9' })])).toMatchObject({ code: '', trade_ids: 't9' })
  })

  it('is added to those that the client has', () => {
    expect(withTradeId(client({ trade_ids: 'T1 MCX:T2' }), 'T9').trade_ids).toBe('T1 MCX:T2 T9')
    expect(withTradeId(client({}), 'T9').trade_ids).toBe('T9')
  })
})

describe('the PAN that is sent', () => {
  it('goes back as it came when nobody typed another one', () => {
    expect(panToSend(' ', '…234F', null)).toBe('…234F')
    expect(panToSend(' ABCDE1234F ', '…999Z', null)).toBe('ABCDE1234F')
    expect(panToSend('', null, null)).toBeNull()
  })

  it('is none for a client of a broker account', () => {
    expect(panToSend('ABCDE1234F', '…234F', 'B01')).toBeNull()
  })
})

describe('a list from a file', () => {
  it('is read as UTF-8, or else in the alphabet of Windows', () => {
    expect(textOf(new TextEncoder().encode('Café').buffer)).toBe('Café')
    expect(textOf(new Uint8Array([0x43, 0x61, 0x66, 0xe9]).buffer)).toBe('Café')
  })

  it('names the first of many codes', () => {
    expect(codesInWords([], 'new')).toBe('0 new')
    expect(codesInWords(['A', 'B'], 'changed')).toBe('2 changed: A, B')
    const many = Array.from({ length: 1012 }, (_, i) => `C${i}`)
    expect(codesInWords(many, 'new')).toMatch(/^1,012 new: C0, .*, C11 and 1,000 more$/)
  })

  it('says which lines are left out', () => {
    expect(refusedInWords({ reason: 'The PAN is not valid.', lines: 1, first_line: 3 })).toBe('Line 3 is left out: The PAN is not valid.')
    expect(refusedInWords({ reason: 'The PAN is not valid.', lines: 2, first_line: 3 })).toBe('2 lines are left out, the first is line 3: The PAN is not valid.')
  })
})

it('counts the clients of each broker account', () => {
  const clients = [client({ broker_account: 'B01' }), client({}), client({ broker_account: 'B01' })]
  expect([...clientsByAccount(clients)]).toEqual([['B01', 2]])
})
