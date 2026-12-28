// Every column of one line, name and figure line by line, with what can be done with it: the row's own actions (the same
// as a right-click on the wide grid), copy, and for a group the Excel export of its table.
import { CopyIcon, FileSpreadsheetIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { copyText } from '@/lib/clipboard'
import { toast } from '@/lib/toast'
import { cn } from '@/lib/utils'
import { WITH_BELOW } from '../ExportMenu'
import { FIGURE, MARK_TEXT } from '../look'
import type { Detail } from './detail'
import { DETAIL_CAPTION, DETAIL_LINE, DETAIL_LIST, DETAIL_VALUE, MARK_REASON } from './look'
import { PhoneSheet } from './PhoneSheet'

export function DetailsSheet({ open, onClose, detail, onExport }: { open: boolean; onClose: () => void; detail: Detail | null; onExport: (g: NonNullable<Detail['group']>, below: boolean) => void }) {
  if (!detail) return null
  const act = (f: () => void) => () => {
    onClose()
    // once the sheet has let go of the focus: the action may open a window of its own
    setTimeout(f)
  }
  const { group } = detail
  const copy = () => {
    const ok = copyText([detail.label, ...detail.lines.map((l) => `${l.caption}\t${l.text}`)].join('\n'))
    toast.push(ok ? { tone: 'info', title: `Copied: ${detail.label}` } : { tone: 'warn', title: 'Copy did not work', body: 'This browser blocked the clipboard.' })
  }
  return (
    <PhoneSheet open={open} onClose={onClose} title={detail.title} about={detail.under || undefined}>
      <div className="flex flex-col gap-3">
        {detail.mark && <p className={cn(MARK_REASON, MARK_TEXT[detail.mark.tone])}>{detail.mark.reason}</p>}
        <div className="flex flex-wrap gap-1.5">
          {detail.actions.map((a) => (
            <Button key={a.label} variant={a.destructive ? 'destructive' : 'outline'} size="lg" onClick={act(a.onSelect)}>
              {a.icon && <a.icon data-icon="inline-start" />}
              {a.label}
            </Button>
          ))}
          <Button variant="outline" size="lg" onClick={copy}>
            <CopyIcon data-icon="inline-start" />
            Copy
          </Button>
          {group && (
            <Button variant="outline" size="lg" onClick={act(() => onExport(group, false))}>
              <FileSpreadsheetIcon data-icon="inline-start" />
              {detail.hasLevels ? 'Export its table' : 'Export to Excel'}
            </Button>
          )}
          {group && detail.hasLevels && (
            <Button variant="outline" size="lg" onClick={act(() => onExport(group, true))}>
              <FileSpreadsheetIcon data-icon="inline-start" />
              Export {WITH_BELOW.toLowerCase()}
            </Button>
          )}
        </div>
        <dl className={DETAIL_LIST}>
          {detail.lines.map((l) => (
            <div key={l.id} className={DETAIL_LINE}>
              <dt className={DETAIL_CAPTION}>{l.caption}</dt>
              <dd className={cn(DETAIL_VALUE, l.figure && FIGURE, l.tone)}>{l.content}</dd>
            </div>
          ))}
        </dl>
      </div>
    </PhoneSheet>
  )
}
