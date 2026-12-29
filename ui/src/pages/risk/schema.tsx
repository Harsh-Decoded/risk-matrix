// The columns of the tables of Risk control.
import { SeverityBadge, StatusBadge } from '@/components/app/badges'
import type { GridColumn } from '@/grid/core/gridColumn'
import { whomColumns, type NameOf } from '@/workspace/whomColumns'
import type { ClientFunds, DeskLine } from '@/lib/server/types'
import { LIMITS } from '@/lib/server/words.gen'
import { capital, limitedAmount, limitName, segmentName, severityName } from '@/lib/words'
import { conditionInWords, figureName, whomInWords } from './ruleLines'
import { EVERY_SEGMENT, type UseRow } from './rules'

const number = (text: string | null | undefined) => (text === null || text === undefined ? null : Number(text))

export function limitsSchema(nameOf: NameOf): GridColumn<DeskLine>[] {
  return [
    ...whomColumns(nameOf),
    { id: 'segment', header: 'Segment', width: 110, value: (l) => (l.segment ? segmentName(l.segment) : EVERY_SEGMENT) },
    ...LIMITS.map(
      ({ code, field, name, unit }): GridColumn<DeskLine> => ({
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
  { id: 'state', header: 'State', width: 90, value: (r) => severityName(r.usage.severity), render: (r) => <SeverityBadge severity={r.usage.severity} /> },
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

const orAll = (codes: string | undefined) => (codes === undefined ? 'All' : codes.replaceAll(' ', ', '))

export const rulesSchema: GridColumn<DeskLine>[] = [
  { id: 'name', header: 'Name', width: 220, value: (l) => l.name ?? null },
  { id: 'severity', header: 'Severity', width: 90, value: (l) => severityName(l.severity ?? null), render: (l) => <SeverityBadge severity={l.severity ?? null} /> },
  { id: 'figure', header: 'Figure', width: 260, value: (l) => figureName(l.figure) },
  { id: 'condition', header: 'Condition', width: 220, value: (l) => conditionInWords(l.figure, l.condition ?? '') },
  { id: 'whom', header: 'For', width: 200, value: (l) => capital(whomInWords(l)) },
  { id: 'underlyings', header: 'Underlyings', width: 150, value: (l) => orAll(l.underlyings) },
  { id: 'message', header: 'Message', width: 280, value: (l) => l.message ?? null },
]
