// Every step of the margin of a client or a broker account, as it was at the moment of asking.
import { useQuery } from '@tanstack/react-query'
import { CopyIcon, RotateCwIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { DialogBody, DialogFrame } from '@/components/app/DialogFrame'
import { ErrorState, LoadingRows } from '@/components/app/states'
import { useOpener } from '@/hooks/use-opener'
import { copyText } from '@/lib/clipboard'
import { fmtClock } from '@/lib/format'
import { api } from '@/lib/server/api'
import type { MarginSteps } from '@/lib/server/types'
import { toast } from '@/lib/toast'

/** Shown for as long as there is a code. */
export function MarginStepsDialog({ code, onClose }: { code: string | null; onClose: () => void }) {
  const opener = useOpener(code !== null)
  return (
    <Dialog open={code !== null} onOpenChange={(open) => !open && onClose()}>
      <DialogFrame className="sm:max-w-5xl" finalFocus={opener}>
        {code !== null && <Steps key={code} code={code} />}
      </DialogFrame>
    </Dialog>
  )
}

function Steps({ code }: { code: string }) {
  const q = useQuery({
    queryKey: ['margin-steps', code],
    queryFn: () => api<MarginSteps>(`/api/margin-steps/${encodeURIComponent(code)}`),
    // the figures move, so the steps of an earlier look are never shown again
    gcTime: 0,
  })
  const copy = () => {
    const isDone = copyText(q.data?.text ?? '')
    toast.push(isDone ? { tone: 'info', title: 'The steps are copied' } : { tone: 'bad', title: 'The steps could not be copied' })
  }
  return (
    <>
      <DialogHeader>
        <DialogTitle>Margin of {code}, step by step</DialogTitle>
        <DialogDescription>{q.data ? `As it was at ${fmtClock(q.dataUpdatedAt)}. Amounts are in rupees.` : 'Amounts are in rupees.'}</DialogDescription>
      </DialogHeader>
      <DialogBody>
        <ErrorState error={q.error} what="The steps are missing" />
        {q.isPending && <LoadingRows rows={12} />}
        {q.data && <pre className="font-mono text-xs">{q.data.text}</pre>}
      </DialogBody>
      <DialogFooter showCloseButton>
        <Button variant="outline" onClick={copy} disabled={!q.data}>
          <CopyIcon data-icon="inline-start" />
          Copy
        </Button>
        <Button variant="outline" onClick={() => void q.refetch()} disabled={q.isFetching}>
          <RotateCwIcon data-icon="inline-start" />
          As it is now
        </Button>
      </DialogFooter>
    </>
  )
}
