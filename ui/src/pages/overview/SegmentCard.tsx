// Today's MTM of each segment, as bars from one line in the middle: a loss to the left, a gain to the right.
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Note } from '@/components/app/text'
import { fmtInt } from '@/lib/format'
import type { SegmentMtm } from '@/lib/live/sums'
import type { MoneyUnit } from '@/lib/money'
import { Result } from './Result'

export function SegmentCard({ shares, unit }: { shares: readonly SegmentMtm[]; unit: MoneyUnit }) {
  const largest = Math.max(1, ...shares.map((s) => Math.abs(s.mtm ?? 0)))
  return (
    <Card>
      <CardHeader>
        <CardTitle>MTM by segment</CardTitle>
        <CardDescription>Today, losses to the left and gains to the right.</CardDescription>
      </CardHeader>
      <CardContent>
        <ul className="flex flex-col gap-3">
          {shares.map(({ code, name, mtm: known, unknown }) => {
            const mtm = known ?? 0
            const style = { width: `${(Math.abs(mtm) / largest) * 100}%`, minWidth: 2 }
            return (
              <li key={code} className="flex flex-col gap-1">
                <span className="flex items-baseline justify-between gap-2">
                  <span className="truncate">{name}</span>
                  {known === null ? <span className="text-muted-foreground">Not known</span> : <Result value={known} unit={unit} />}
                </span>
                <span className="grid grid-cols-2" aria-hidden="true">
                  <span className="flex h-2 justify-end border-r border-muted-foreground">{mtm < 0 && <span className="h-full rounded-l-sm bg-destructive" style={style} />}</span>
                  <span className="flex h-2">{mtm > 0 && <span className="h-full rounded-r-sm bg-success" style={style} />}</span>
                </span>
                {known !== null && unknown > 0 && <Note className="text-xs">Without {unknown === 1 ? 'a position' : `${fmtInt(unknown)} positions`} whose MTM is not known</Note>}
              </li>
            )
          })}
        </ul>
      </CardContent>
    </Card>
  )
}
