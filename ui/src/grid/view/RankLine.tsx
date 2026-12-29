// A number column's top / bottom N in its header filter: keep the lines whose figure is among the N largest or
// smallest, worked out again as the figures move. Picking the chosen side again turns it off.
import { useId, useState } from 'react'
import { Field, FieldTitle } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { ToolbarChoice, ToolbarChoiceItem } from '@/components/app/toolbar'
import { readCount, type RankDir } from '../core/rank'
import type { RankFilter } from '../core/sheet'

export function RankLine({ caption, rank, onChange }: { caption: string; rank: RankFilter | undefined; onChange: (r: Omit<RankFilter, 'field'> | null) => void }) {
  const id = useId()
  const [n, setN] = useState(rank?.n ?? 10)
  // a count set elsewhere (a layout opened, a chip taken away) shows here
  const [seen, setSeen] = useState(rank?.n)
  if (seen !== rank?.n) {
    setSeen(rank?.n)
    if (rank) setN(rank.n)
  }
  // the box keeps what is typed until Enter or leaving it, so it can be emptied to type another count
  const [typed, setTyped] = useState<string | undefined>(undefined)
  const commit = () => {
    if (typed === undefined) return
    setTyped(undefined)
    const v = readCount(typed)
    if (v === undefined || v === n) return
    setN(v)
    if (rank) onChange({ dir: rank.dir, n: v })
  }
  return (
    <Field orientation="horizontal">
      <FieldTitle id={id}>Keep</FieldTitle>
      <ToolbarChoice value={rank ? [rank.dir] : []} onValueChange={(v) => onChange(v[0] ? { dir: v[0] as RankDir, n } : null)} aria-labelledby={id}>
        <ToolbarChoiceItem value="top">Top</ToolbarChoiceItem>
        <ToolbarChoiceItem value="bottom">Bottom</ToolbarChoiceItem>
      </ToolbarChoice>
      <Input
        type="number"
        min={1}
        inputMode="numeric"
        aria-label={`${caption}: how many to keep`}
        className="w-16"
        value={typed ?? String(n)}
        onChange={(e) => setTyped(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key !== 'Enter') return
          e.preventDefault()
          commit()
        }}
      />
    </Field>
  )
}
