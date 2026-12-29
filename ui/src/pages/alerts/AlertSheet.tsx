// One alert in a sheet from the right: what it says, about whom and what, how long it held, and who has seen it.
import { Fragment } from 'react'
import { AppWindowIcon, CheckIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { ScrollArea } from '@/components/ui/scroll-area'
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from '@/components/ui/sheet'
import { StatusBadge } from '@/components/app/badges'
import { Wrap } from '@/components/app/text'
import { useOpener } from '@/hooks/use-opener'
import { fmtTime } from '@/lib/format'
import type { DayAlert } from '@/lib/server/types'
import { duration, SEVERITY, stateOf } from './rules'

type Actions = {
  /** missing when the user may not */
  onAcknowledge?: (alert: DayAlert) => void
  onOpenClient: (alert: DayAlert) => void
}

export function AlertSheet({ alert, onClose, ...actions }: { alert: DayAlert | null; onClose: () => void } & Actions) {
  const opener = useOpener(!!alert)
  return (
    <Sheet open={!!alert} onOpenChange={(open) => !open && onClose()}>
      <SheetContent className="gap-0 data-[side=right]:w-[min(36rem,100vw)] data-[side=right]:sm:max-w-none" finalFocus={opener}>
        {alert && <Details key={alert.number} alert={alert} {...actions} />}
      </SheetContent>
    </Sheet>
  )
}

const lasted = ({ raised_at, ended_at }: DayAlert) => (ended_at === null ? `${fmtTime(raised_at)}, still open` : `${fmtTime(raised_at)}, for ${duration(raised_at, ended_at)}`)

function Details({ alert, onAcknowledge, onOpenClient }: { alert: DayAlert } & Actions) {
  const { who, name, is_account, severity, breached_at } = alert
  const seen = alert.acknowledged_at && `${alert.acknowledged_by}, ${fmtTime(alert.acknowledged_at)}`
  const facts = [
    [is_account ? 'Broker account' : 'Client', name ? `${who}, ${name}` : who],
    ['Segment', alert.segment],
    ['Underlying', alert.underlying],
    ['Contract', alert.contract],
    ['Raised', lasted(alert)],
    ['Breach since', breached_at && fmtTime(breached_at)],
    ['Acknowledged', seen && (alert.is_unseen ? `${seen}, before it became a breach` : seen)],
    ['Comment', alert.comment],
  ].filter(([, value]) => value)
  return (
    <>
      <SheetHeader>
        <SheetTitle className="flex flex-wrap items-center gap-2">
          {alert.kind}
          <StatusBadge tone={SEVERITY[severity].tone}>{SEVERITY[severity].name}</StatusBadge>
          <StatusBadge tone={alert.ended_at === null ? 'accent' : 'neutral'}>{stateOf(alert)}</StatusBadge>
        </SheetTitle>
        <SheetDescription>Alert {alert.number}</SheetDescription>
      </SheetHeader>
      <ScrollArea className="min-h-0 flex-1 px-6">
        <div className="flex flex-col gap-4">
          <p>
            <Wrap>{alert.message}</Wrap>
          </p>
          <dl className="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-1">
            {facts.map(([label, value]) => (
              <Fragment key={label}>
                <dt className="text-muted-foreground">{label}</dt>
                <dd>
                  <Wrap>{value}</Wrap>
                </dd>
              </Fragment>
            ))}
          </dl>
        </div>
      </ScrollArea>
      <SheetFooter className="flex-row flex-wrap">
        {onAcknowledge && alert.is_unseen && (
          <Button onClick={() => onAcknowledge(alert)}>
            <CheckIcon data-icon="inline-start" />
            Acknowledge
          </Button>
        )}
        {!is_account && (
          <Button variant="outline" onClick={() => onOpenClient(alert)}>
            <AppWindowIcon data-icon="inline-start" />
            Open client
          </Button>
        )}
      </SheetFooter>
    </>
  )
}
