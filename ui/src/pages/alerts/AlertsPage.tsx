// The alerts of a day: who is beyond a limit or close to one, and what nobody has looked at yet. The tiles count them by
// kind and filter the table. New alerts appear by themselves. Enter or a double click opens one.
import { useCallback, useMemo, useState } from 'react'
import { AppWindowIcon, CheckCheckIcon, CheckIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Separator } from '@/components/ui/separator'
import { StatusBadge } from '@/components/app/badges'
import { ErrorState } from '@/components/app/states'
import { FilterTile, FilterTiles, ToolbarChoice, ToolbarChoiceItem } from '@/components/app/toolbar'
import { DataGrid } from '@/grid/DataGrid'
import type { RowAction } from '@/grid/types'
import { clientWindow } from '@/lib/clientWindow'
import { fmtInt, istToday } from '@/lib/format'
import { may } from '@/lib/server/api'
import { useUser } from '@/lib/server/session'
import type { DayAlert } from '@/lib/server/types'
import { PageToolbar } from '@/workspace/PageToolbar'
import { AcknowledgeDialog } from './AcknowledgeDialog'
import { AlertSheet } from './AlertSheet'
import { useDayAlerts } from './data'
import { inAlerts, inClients, isIn, kindsOf, SEVERITY, unseenOf, VIEWS, type Kind, type View } from './rules'
import { alertsLook, alertsSchema } from './schema'

const NONE: DayAlert[] = []
const NEWEST = ''
const rowKey = (a: DayAlert) => String(a.number)
const EMPTY: Record<View, string> = { review: 'Nothing waits for a review', open: 'No alert is open', all: 'No alert on this day' }

export function AlertsPage() {
  const user = useUser()
  const canAcknowledge = may(user, 'alerts.acknowledge')
  const [day, setDay] = useState(NEWEST)
  const [view, setView] = useState<View>('review')
  const [kind, setKind] = useState<string | null>(null)
  const [openNumber, setOpenNumber] = useState<number | null>(null)
  const [asked, setAsked] = useState<readonly DayAlert[] | null>(null)
  const q = useDayAlerts(day)
  const all = q.data?.alerts ?? NONE
  const shownDay = q.data?.day ?? ''

  const inView = useMemo(() => all.filter((a) => isIn(view, a)), [all, view])
  const kinds = useMemo(() => kindsOf(inView), [inView])
  // a kind that is not there any more filters nothing
  const picked = kinds.some((k) => k.name === kind) ? kind : null
  const rows = useMemo(() => (picked === null ? inView : inView.filter((a) => a.kind === picked)), [inView, picked])
  const unseen = useMemo(() => unseenOf(rows), [rows])
  const open = all.find((a) => a.number === openNumber) ?? null

  const openClient = useCallback((a: DayAlert) => {
    setOpenNumber(null)
    clientWindow.open(a.who)
  }, [])
  const rowMenu = useCallback(
    (a: DayAlert): RowAction[] => [
      ...(canAcknowledge && a.is_unseen ? [{ label: 'Acknowledge', icon: CheckIcon, onSelect: () => setAsked([a]) }] : []),
      ...(a.is_account ? [] : [{ label: 'Open client', icon: AppWindowIcon, onSelect: () => openClient(a) }]),
    ],
    [canAcknowledge, openClient],
  )

  return (
    <div className="flex h-full min-h-0 flex-col gap-2 p-2">
      <h1 className="sr-only">Alerts</h1>
      <PageToolbar>
        <ToolbarChoice aria-label="Show" value={[view]} onValueChange={([wanted]) => wanted && setView(wanted as View)}>
          {VIEWS.map(({ value, label }) => (
            <ToolbarChoiceItem key={value} value={value}>
              {label} {fmtInt(all.filter((a) => isIn(value, a)).length)}
            </ToolbarChoiceItem>
          ))}
        </ToolbarChoice>
        <Separator orientation="vertical" />
        <Label htmlFor="alerts-day">Day</Label>
        <Input id="alerts-day" type="date" className="w-36" value={day || shownDay} max={istToday()} onChange={(e) => setDay(e.target.value)} />
        {day !== NEWEST && (
          <Button variant="ghost" size="sm" onClick={() => setDay(NEWEST)}>
            Newest day
          </Button>
        )}
        {canAcknowledge && (
          <>
            <Separator orientation="vertical" />
            <Button variant="ghost" size="sm" disabled={unseen.length === 0} onClick={() => setAsked(unseen)}>
              <CheckCheckIcon data-icon="inline-start" />
              Acknowledge {unseen.length > 0 && inAlerts(unseen.length)}
            </Button>
          </>
        )}
      </PageToolbar>
      <ErrorState error={q.error} what="The alerts are missing" onRetry={() => void q.refetch()} />
      <KindTiles kinds={kinds} picked={picked} onPick={setKind} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="alerts"
          label="Alerts"
          schema={alertsSchema}
          data={rows}
          rowKey={rowKey}
          viewKey={`${day} ${view} ${picked}`}
          loading={q.isPending}
          defaultDensity="normal"
          builtIn={alertsLook}
          footer={false}
          onRowClick={(a) => setOpenNumber(a.number)}
          rowMenu={rowMenu}
          empty={q.data?.day === null ? 'No trading day is loaded yet' : EMPTY[view]}
        />
      </div>
      <AlertSheet
        alert={open}
        onClose={() => setOpenNumber(null)}
        onAcknowledge={canAcknowledge ? (a) => setAsked([a]) : undefined}
        onOpenClient={openClient}
      />
      {asked && (
        <AcknowledgeDialog
          day={shownDay}
          alerts={asked}
          onClose={() => setAsked(null)}
          onDone={() => {
            setAsked(null)
            setOpenNumber(null)
          }}
        />
      )}
    </div>
  )
}

function KindTiles({ kinds, picked, onPick }: { kinds: readonly Kind[]; picked: string | null; onPick: (kind: string | null) => void }) {
  if (kinds.length === 0) return null
  return (
    <FilterTiles aria-label="Kinds of alerts" value={picked === null ? [] : [picked]} onValueChange={([kind]) => onPick(kind ?? null)}>
      {kinds.map(({ name, count, clients, severity }) => (
        <FilterTile key={name} value={name}>
          <span className="flex items-center gap-2">
            {name}
            <StatusBadge tone={SEVERITY[severity].tone}>{SEVERITY[severity].name}</StatusBadge>
          </span>
          <span className="font-mono text-base">{fmtInt(count)}</span>
          <span className="text-muted-foreground">{inClients(clients)}</span>
        </FilterTile>
      ))}
    </FilterTiles>
  )
}
