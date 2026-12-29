import { describe, expect, it } from 'vitest'
import { dayAlerts } from '@/lib/server/samples.gen'
import type { DayAlert } from '@/lib/server/types'
import { aboutOf, duration, isIn, kindsOf, unseenOf, VIEWS } from './rules'

const sample: DayAlert = dayAlerts.alerts[0]!
const alert = (changed: Partial<DayAlert>): DayAlert => ({ ...sample, ended_at: null, is_unseen: true, ...changed })
const views = (a: DayAlert) => VIEWS.map((v) => v.value).filter((v) => isIn(v, a))

describe('alerts', () => {
  it('wait for a review until somebody has seen them, also when they ended by themselves', () => {
    expect(views(alert({}))).toEqual(['review', 'open', 'all'])
    expect(views(alert({ ended_at: sample.raised_at }))).toEqual(['review', 'all'])
    expect(views(alert({ is_unseen: false }))).toEqual(['open', 'all'])
    expect(unseenOf([alert({ is_unseen: false }), alert({ number: 2 })]).map((a) => a.number)).toEqual([2])
  })
  it('are counted by kind, the worst kind first', () => {
    const of = (kind: string, who: string, severity: DayAlert['severity']) => alert({ kind, who, severity })
    const kinds = kindsOf([of('Loss', 'C1', 'warning'), of('Loss', 'C1', 'warning'), of('Margin', 'C1', 'warning'), of('Margin', 'C2', 'breach')])
    expect(kinds).toEqual([
      { name: 'Margin', count: 2, clients: 2, severity: 'breach' },
      { name: 'Loss', count: 2, clients: 1, severity: 'warning' },
    ])
  })
  it('say what they are about as closely as possible', () => {
    expect(aboutOf(alert({}))).toBe(sample.contract)
    expect(aboutOf(alert({ contract: null, underlying: null }))).toBe(sample.segment)
    expect(aboutOf(alert({ contract: null, underlying: null, segment: null }))).toBeNull()
  })
  it('say how long they lasted', () => {
    const after = (seconds: number) => duration('2030-01-01T04:00:00Z', new Date(Date.parse('2030-01-01T04:00:00Z') + seconds * 1000).toISOString())
    expect([-5, 40, 60, 3599, 3600, 7805].map(after)).toEqual(['0 s', '40 s', '1 min', '59 min', '1 h', '2 h 10 min'])
  })
})
