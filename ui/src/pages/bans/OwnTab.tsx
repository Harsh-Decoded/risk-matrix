// The stocks that the desk itself has banned. Such a ban works as one of the exchange, without a penalty.
import { useCallback, useMemo, useState } from 'react'
import { BanIcon, Trash2Icon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Field, FieldError, FieldLabel } from '@/components/ui/field'
import { ConfirmDialog } from '@/components/app/ConfirmDialog'
import { FormDialog } from '@/components/app/FormDialog'
import { ComboField } from '@/components/app/form'
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import type { RowAction } from '@/grid/types'
import { faultOf } from '@/lib/server/change'
import type { Bans } from '@/lib/server/types'
import { useUnderlyings } from '@/lib/server/underlyings'
import { toast } from '@/lib/toast'
import { PageToolbar } from '@/workspace/PageToolbar'
import { useOwnBanChange } from './data'
import { canBeBanned, ownBans, type OwnBan } from './rules'
import { ownSchema } from './schema'

const rowKey = (r: OwnBan) => r.symbol
const NOTHING: string[] = []

export function OwnTab({ bans, canChange }: { bans: Bans | undefined; canChange: boolean }) {
  const own = bans?.own ?? NOTHING
  const rows = useMemo(() => ownBans(own, bans?.stocks ?? []), [own, bans])
  const [isAdding, setAdding] = useState(false)
  const [ending, setEnding] = useState<string | null>(null)
  const rowMenu = useCallback((r: OwnBan): RowAction[] => [{ label: 'End the ban', icon: Trash2Icon, onSelect: () => setEnding(r.symbol), destructive: true }], [])
  return (
    <>
      <PageToolbar>
        {canChange && (
          <Button variant="ghost" size="sm" onClick={() => setAdding(true)}>
            <BanIcon data-icon="inline-start" />
            Ban a stock
          </Button>
        )}
      </PageToolbar>
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="bans.own"
          label="Stocks"
          title="Banned by the desk"
          schema={ownSchema}
          data={rows}
          rowKey={rowKey}
          loading={!bans}
          defaultDensity="normal"
          footer={false}
          rowMenu={canChange ? rowMenu : undefined}
          empty="The desk has banned no stock"
        />
      </div>
      <Note>Clients can only reduce what they have in these stocks, as in a ban of the exchange, but nobody charges a penalty. A new list on the server takes the place of these bans.</Note>
      {isAdding && <BanStock own={own} onClose={() => setAdding(false)} />}
      {ending !== null && <EndBan symbol={ending} onClose={() => setEnding(null)} />}
    </>
  )
}

const FORM = 'own-ban'

function BanStock({ own, onClose }: { own: readonly string[]; onClose: () => void }) {
  const underlyings = useUnderlyings()
  const [symbol, setSymbol] = useState('')
  const save = useOwnBanChange((change) => {
    toast.push({ tone: 'info', title: `${change.symbol} is banned`, body: 'The ban counts from the next check, within a second.' })
    onClose()
  })
  const fault = faultOf(save.error, 'symbol')
  const symbols = useMemo(() => canBeBanned(underlyings.data?.underlyings ?? [], own), [underlyings.data, own])
  return (
    <FormDialog
      id={FORM}
      title="Ban a stock"
      description="From now on nobody should add to positions in its futures and options. What the day began with may be held, so who has added to it today already holds too much."
      save={save}
      failed="The stock was not banned"
      fields={['symbol']}
      overtaken={{ title: `Somebody else has banned ${symbol} in the meantime`, text: 'There is nothing more to do.' }}
      action="Ban stock"
      isReady={symbol !== ''}
      onSubmit={() => save.mutate({ symbol, is_banned: true })}
      onClose={onClose}
    >
      <Field data-invalid={fault !== null || undefined}>
        <FieldLabel>Stock</FieldLabel>
        <ComboField aria-label="Stock" value={symbol} options={symbols.map((s) => ({ value: s, label: s }))} onValueChange={setSymbol} />
        {fault && <FieldError>{fault}</FieldError>}
      </Field>
      <ErrorState error={underlyings.error} what="The list of stocks is missing" />
    </FormDialog>
  )
}

function EndBan({ symbol, onClose }: { symbol: string; onClose: () => void }) {
  const end = useOwnBanChange(() => {
    toast.push({ tone: 'info', title: `The ban of ${symbol} is over` })
    onClose()
  })
  return (
    <ConfirmDialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={`End the desk's ban of ${symbol}?`}
      action="End the ban"
      destructive
      pending={end.isPending}
      onConfirm={() => end.mutate({ symbol, is_banned: false })}
    >
      <p>Clients can add to their positions again without a warning, unless the exchange has banned the stock too.</p>
      <ErrorState error={end.error} what="The ban has not ended" className="mt-2" />
    </ConfirmDialog>
  )
}
