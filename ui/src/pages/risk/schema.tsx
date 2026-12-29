// The columns of the three tables of Risk control.
import { StatusBadge, type Tone } from '@/components/app/badges'
import type { GridColumn } from '@/grid/core/gridColumn'
import type { ClientFunds, LimitFields } from '@/lib/server/types'
import { LIMITS } from '@/lib/server/words.gen'
import { limitedAmount, limitName, segmentName } from '@/lib/words'
import { codeOf, EVERY_SEGMENT, scopeOf, type Scope, type UseRow } from './rules'

const number = (text: string | null | undefined) => (text === null || text === undefined ? null : Number(text))

const FOR: Record<Scope, string> = { client: 'Client', broker_account: 'Broker account', everyone: 'Every client' }

export function limitsSchema(nameOf: (line: LimitFields) => string | null): GridColumn<LimitFields>[] {
  return [
    { id: 'for', header: 'For', width: 120, value: (l) => FOR[scopeOf(l)] },
    { id: 'code', header: 'Code', width: 100, value: codeOf },
    { id: 'name', header: 'Name', width: 180, value: nameOf },
    { id: 'segment', header: 'Segment', width: 110, value: (l) => (l.segment ? segmentName(l.segment) : EVERY_SEGMENT) },
    ...LIMITS.map(
      ({ code, field, name, unit }): GridColumn<LimitFields> => ({
        id: code,
        header: name,
        kind: 'number',
        decimals: unit === 'percent' ? 1 : 0,
        money: unit === 'rupees',
        width: 130,
        value: (l) => number(l[field]),
      }),
    ),
    { id: 'warn', header: 'Warning from', kind: 'number', decimals: 0, width: 110, value: (l) => number(l.warn_percent) },
  ]
}

const STATE: Record<string, { name: string; tone: Tone }> = {
  breach: { name: 'Breach', tone: 'destructive' },
  warning: { name: 'Warning', tone: 'warning' },
}
const WITHIN = { name: 'Within', tone: 'success' } as const
const stateOf = (r: UseRow) => STATE[r.usage.severity] ?? WITHIN

export const usesSchema: GridColumn<UseRow>[] = [
  { id: 'client', header: 'Client', width: 100, value: (r) => r.client.code },
  { id: 'name', header: 'Name', width: 180, value: (r) => r.client.name },
  { id: 'limit', header: 'Limit', width: 220, value: (r) => limitName(r.usage.limited) },
  { id: 'about', header: 'About', width: 200, value: (r) => r.usage.about || null },
  {
    id: 'figure',
    header: 'Now',
    kind: 'number',
    width: 140,
    value: (r) => r.usage.figure,
    render: ({ usage }) => (usage.figure === null ? 'No funds' : limitedAmount(usage.limited, usage.figure)),
  },
  { id: 'amount', header: 'Allowed', kind: 'number', width: 140, value: (r) => r.usage.limit, render: ({ usage }) => limitedAmount(usage.limited, usage.limit) },
  { id: 'share', header: 'Percent used', kind: 'number', decimals: 1, width: 110, value: (r) => r.usage.share },
  { id: 'state', header: 'State', width: 90, value: (r) => stateOf(r).name, render: (r) => <StatusBadge tone={stateOf(r).tone}>{stateOf(r).name}</StatusBadge> },
]

export const fundsSchema: GridColumn<ClientFunds>[] = [
  { id: 'client', header: 'Client', width: 100, value: (r) => r.code },
  { id: 'name', header: 'Name', width: 220, value: (r) => r.name },
  { id: 'ledger', header: 'Ledger', kind: 'number', money: true, colour: 'pnl', width: 140, value: (r) => number(r.ledger) },
  { id: 'ad_hoc', header: 'Ad hoc funds', kind: 'number', money: true, width: 140, value: (r) => number(r.ad_hoc) },
  { id: 'funds', header: 'Funds', kind: 'number', money: true, colour: 'pnl', width: 140, value: (r) => (r.ledger === null && r.ad_hoc === null ? null : Number(r.ledger) + Number(r.ad_hoc)) },
  {
    id: 'by_hand',
    header: 'Ad hoc funds from',
    width: 140,
    value: (r) => (r.by_hand !== null ? 'This page' : r.ad_hoc === null ? 'Nowhere' : 'The list'),
    render: (r, { text }) => (r.by_hand !== null ? <StatusBadge tone="accent">{text}</StatusBadge> : text),
  },
]
