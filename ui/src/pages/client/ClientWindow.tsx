// The window of one client over any page: what the risk desk has to notice, how much of each limit is used, and all
// positions, by underlying and by kind.
import { useMemo, useState } from 'react'
import { Field, FieldLabel } from '@/components/ui/field'
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from '@/components/ui/sheet'
import { StatusBadge } from '@/components/app/badges'
import { ComboField, SelectField } from '@/components/app/form'
import { EmptyState, LoadingRows } from '@/components/app/states'
import { WarningAlert } from '@/components/app/surfaces'
import { InlineStat } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import { AlertDescription } from '@/components/ui/alert'
import { clientWindow, useClientWindow } from '@/lib/clientWindow'
import { fmtClock, fmtDate, fmtInt } from '@/lib/format'
import { useBook } from '@/lib/live/live'
import { concernsOf } from '@/lib/live/marks'
import type { ClientRow, PositionRow } from '@/lib/live/rows'
import type { LiveUsage } from '@/lib/server/types'
import { limitedAmount, limitName } from '@/lib/words'
import { clientLabel, rowMark } from '../positions/rules'
import { byUnderlying, choices, type UnderlyingLine } from './rollup'
import { futuresOfClient, optionsOfClient, positionsOfClient, underlyingsOfClient } from './schema'

export function ClientWindow() {
  const code = useClientWindow()
  return (
    <Sheet open={code !== null} onOpenChange={(open) => !open && clientWindow.close()}>
      <SheetContent side="right" className="flex flex-col gap-0 p-0 data-[side=right]:w-[min(84rem,100vw)] data-[side=right]:sm:max-w-none">
        {code !== null && <Content key={code} code={code} />}
      </SheetContent>
    </Sheet>
  )
}

const rupees = (amount: number | null | undefined) => (amount === null || amount === undefined ? '—' : fmtInt(Math.round(amount)))
const positionKey = (r: PositionRow) => r.key
const underlyingKey = (l: UnderlyingLine) => String(l.id)

function Content({ code }: { code: string }) {
  const book = useBook()
  const client = book.clients.find((c) => c.code === code)
  return (
    <>
      <SheetHeader className="gap-1 border-b px-4 py-2.5 pr-12">
        <SheetTitle>{client ? clientLabel(client) : code}</SheetTitle>
        <SheetDescription render={<div />} className="flex flex-wrap gap-x-4 gap-y-1">
          {client ? <Figures client={client} /> : 'One client'}
        </SheetDescription>
      </SheetHeader>
      <div className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto px-4 py-3">
        {client ? (
          <Positions client={client} clients={book.clients} all={book.positions} />
        ) : book.isKnown ? (
          <EmptyState title="This client has no positions and no funds" hint="Or your role does not show the client." />
        ) : (
          <LoadingRows rows={12} />
        )}
      </div>
    </>
  )
}

function Figures({ client }: { client: ClientRow }) {
  const { margin, available, used } = client
  return (
    <>
      <InlineStat label="MTM" tone={client.dayMtm < 0 ? 'destructive' : undefined}>
        {rupees(client.dayMtm)}
      </InlineStat>
      <InlineStat label="Monthly MTM" tone={client.monthMtm < 0 ? 'destructive' : undefined}>
        {rupees(client.monthMtm)}
      </InlineStat>
      <InlineStat label="Funds">{rupees(client.funds)}</InlineStat>
      <InlineStat label="Margin">{rupees(margin?.total)}</InlineStat>
      <InlineStat label="Available" tone={available !== null && available < 0 ? 'destructive' : undefined}>
        {rupees(available)}
      </InlineStat>
      <InlineStat label="Used">{used === null ? '—' : `${used.toFixed(1)} %`}</InlineStat>
      {margin?.peak && (
        <InlineStat label="Peak" title={fmtClock(margin.peak.at)}>
          {rupees(margin.peak.margin)}
        </InlineStat>
      )}
      {client.brokerAccount && <InlineStat label="Broker account">{client.brokerAccount}</InlineStat>}
    </>
  )
}

const TONES = { breach: 'destructive', warning: 'warning' } as const

function LimitUse({ usage: { limited, about, figure, limit, severity } }: { usage: LiveUsage }) {
  return (
    <StatusBadge tone={TONES[severity as keyof typeof TONES] ?? 'neutral'}>
      {limitName(limited)}
      {about && ` (${about})`}: {figure === null ? 'not known' : limitedAmount(limited, figure)} of {limitedAmount(limited, limit)}
    </StatusBadge>
  )
}

const ALL = ''

function Positions({ client, clients, all }: { client: ClientRow; clients: readonly ClientRow[]; all: readonly PositionRow[] }) {
  const [underlying, setUnderlying] = useState(ALL)
  const [expiry, setExpiry] = useState(ALL)
  const own = useMemo(() => all.filter((r) => r.instrument && r.client.code === client.code), [all, client.code])
  const ofUnderlying = useMemo(() => (underlying === ALL ? own : own.filter((r) => String(r.instrument?.underlying.id) === underlying)), [own, underlying])
  const rows = useMemo(() => (expiry === ALL ? ofUnderlying : ofUnderlying.filter((r) => r.instrument?.expiry === expiry)), [ofUnderlying, expiry])
  const lines = useMemo(() => byUnderlying(rows), [rows])
  const options = useMemo(() => rows.filter((r) => r.instrument?.kind === 'option'), [rows])
  const futures = useMemo(() => rows.filter((r) => r.instrument?.kind === 'future'), [rows])
  const { breaches, gaps } = concernsOf(client)

  const clientChoices = useMemo(() => clients.map((c) => ({ value: c.code, label: clientLabel(c) })), [clients])
  const underlyingChoices = [{ value: ALL, label: 'All' }, ...choices(own).underlyings.map((u) => ({ value: String(u.id), label: u.symbol }))]
  const expiryChoices = [{ value: ALL, label: 'All' }, ...choices(ofUnderlying).expiries.map((e) => ({ value: e, label: fmtDate(e) }))]

  return (
    <>
      {(breaches.length > 0 || gaps.length > 0) && (
        <WarningAlert>
          <AlertDescription>{[...breaches, ...gaps].map((reason) => `${reason}.`).join(' ')}</AlertDescription>
        </WarningAlert>
      )}
      {client.limits.length > 0 && (
        <div className="flex flex-wrap gap-1" aria-label="Limits" role="group">
          {client.limits.map((usage, i) => (
            <LimitUse key={i} usage={usage} />
          ))}
        </div>
      )}
      <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
        <Field>
          <FieldLabel>Client</FieldLabel>
          <ComboField aria-label="Client" value={client.code} options={clientChoices} onValueChange={(to) => to && clientWindow.open(to)} required />
        </Field>
        <Field>
          <FieldLabel htmlFor="client-underlying">Underlying</FieldLabel>
          <SelectField
            id="client-underlying"
            value={underlying}
            options={underlyingChoices}
            onValueChange={(to) => {
              setUnderlying(to)
              setExpiry(ALL)
            }}
          />
        </Field>
        <Field>
          <FieldLabel htmlFor="client-expiry">Expiry</FieldLabel>
          <SelectField id="client-expiry" value={expiry} options={expiryChoices} onValueChange={setExpiry} />
        </Field>
      </div>
      <div className="min-h-72 flex-3">
        <DataGrid gridId="client.positions" label="Positions" title="Positions of a client" schema={positionsOfClient} data={rows} rowKey={positionKey} rowTone={rowMark} empty="No positions" />
      </div>
      <div className="min-h-44 flex-2">
        <DataGrid gridId="client.underlyings" label="Underlyings" title="Underlyings of a client" schema={underlyingsOfClient} data={lines} rowKey={underlyingKey} empty="No positions" />
      </div>
      <div className="grid min-h-44 flex-2 grid-cols-1 gap-2 lg:grid-cols-[2fr_1fr]">
        <DataGrid gridId="client.options" label="Options" title="Options of a client" schema={optionsOfClient} data={options} rowKey={positionKey} empty="No options" />
        <DataGrid gridId="client.futures" label="Futures" title="Futures of a client" schema={futuresOfClient} data={futures} rowKey={positionKey} empty="No futures" />
      </div>
    </>
  )
}
