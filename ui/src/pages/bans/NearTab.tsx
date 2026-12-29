// The stocks that may be banned soon.
import { Note } from '@/components/app/text'
import { DataGrid } from '@/grid/DataGrid'
import type { Bans, NearBan } from '@/lib/server/types'
import { nearSchema } from './schema'

const NOTHING: NearBan[] = []
const rowKey = (r: NearBan) => r.symbol

export function NearTab({ bans }: { bans: Bans | undefined }) {
  return (
    <>
      <div className="min-h-0 flex-1">
        <DataGrid
          gridId="bans.near"
          label="Stocks"
          title="Near a ban"
          schema={nearSchema}
          data={bans?.near ?? NOTHING}
          rowKey={rowKey}
          loading={!bans}
          defaultDensity="normal"
          footer={false}
          empty="No stock is near a ban"
        />
      </div>
      <Note>From the exchange's figures of the evening before. A stock is near a ban from 90 percent on, is banned above 95 percent, and is free again below 80 percent.</Note>
    </>
  )
}
