import { describe, expect, it } from 'vitest'
import type { Alert } from '@/lib/server/types'
import { keysOf, messageAbout, newAmong, waitingInWords } from './newAlerts'

const alert = (number: number, severity: Alert['severity'], who = `C${number}`): Alert => ({
  number,
  who,
  severity,
  reason: 'margin_used',
  about: '',
  message: 'Margin used is 95 % of the funds, the limit is 90 %',
  raised_at: 0,
  breached_at: null,
})

describe('new alerts', () => {
  it('are those nobody has heard of and warnings that became a breach', () => {
    const before = keysOf([alert(1, 'warning'), alert(2, 'breach'), alert(3, 'warning')])
    const now = [alert(1, 'breach'), alert(2, 'warning'), alert(3, 'warning'), alert(4, 'warning')]
    expect(newAmong(now, before).map((a) => a.number)).toEqual([1, 4])
  })
})

describe('a message about new alerts', () => {
  it('says all of a single one', () => {
    expect(messageAbout([{ ...alert(1, 'breach'), about: 'NSE F&O' }])).toEqual({
      tone: 'bad',
      href: '/alerts',
      title: 'Breach, C1',
      body: 'NSE F&O: Margin used is 95 % of the funds, the limit is 90 %',
    })
  })
  it('counts several, and names clients with a breach first and nobody twice', () => {
    const many = [alert(1, 'warning'), alert(2, 'warning', 'C1'), alert(3, 'warning'), alert(4, 'breach'), alert(5, 'warning'), alert(6, 'warning')]
    expect(messageAbout(many)).toMatchObject({ tone: 'bad', title: '6 alerts, 1 of them a breach', body: 'C4, C1, C3 and 2 more' })
    expect(messageAbout(many.slice(0, 2))).toMatchObject({ tone: 'warn', title: '2 alerts', body: 'C1' })
  })
})

describe('the name of the bell', () => {
  it('has the count in words', () => {
    expect(waitingInWords({ breaches: 0, warnings: 0 })).toBe('Alerts, none to review')
    expect(waitingInWords({ breaches: 2, warnings: 1200 })).toBe('Alerts, 1,202 to review, 2 of them breaches')
    expect(waitingInWords({ breaches: 1, warnings: 0 })).toBe('Alerts, 1 to review, a breach')
    expect(waitingInWords(null)).toContain('nobody knows')
  })
})
