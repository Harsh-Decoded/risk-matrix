// Shares that clients get or have to deliver at an expiry that is near, and the margin for them. Enter opens the client.
import { ErrorState } from '@/components/app/states'
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import { clientWindow } from '@/lib/clientWindow'
import type { DeliveryLine } from '@/lib/server/types'
import { useDeliveries } from './data'
import { deliverySchema, LARGEST_MARGIN_FIRST } from './schema'

const NONE: DeliveryLine[] = []
const rowKey = (r: DeliveryLine) => [r.client, r.segment, r.underlying, r.expiry].join('|')
const open = (r: DeliveryLine) => clientWindow.open(r.client)

export function DeliveryTab() {
  const q = useDeliveries()
  return (
    <>
      <ErrorState error={q.error} what="The deliveries are missing" onRetry={() => void q.refetch()} />
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="margins.delivery"
          label="Deliveries"
          schema={deliverySchema}
          data={q.data?.deliveries ?? NONE}
          rowKey={rowKey}
          loading={!q.data}
          builtIn={LARGEST_MARGIN_FIRST}
          onRowClick={open}
          empty="Nobody gets or delivers shares in the next trading days"
        />
      </div>
      <Note>Futures and options that end in the money turn into shares. Their margin rises over the last trading days before the expiry and is not part of any total.</Note>
    </>
  )
}
