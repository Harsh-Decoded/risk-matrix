// Above every page: the live figures stand still, and why. A connection that comes back at once is no news.
import { useEffect, useState } from 'react'
import { UnplugIcon } from 'lucide-react'
import { AlertDescription, AlertTitle } from '@/components/ui/alert'
import { WarningAlert } from '@/components/app/surfaces'
import { useLink } from '@/lib/live/live'

const SHOWN_AFTER_MS = 2_000

export function LiveNotice() {
  const { problem } = useLink()
  const isBroken = problem !== null
  const [isShown, setIsShown] = useState(false)
  useEffect(() => {
    if (!isBroken) return
    const timer = setTimeout(() => setIsShown(true), SHOWN_AFTER_MS)
    return () => {
      clearTimeout(timer)
      setIsShown(false)
    }
  }, [isBroken])
  if (!isShown || !isBroken) return null
  return (
    <WarningAlert className="m-2 mb-0 w-auto">
      <UnplugIcon />
      <AlertTitle>The live figures stand still</AlertTitle>
      <AlertDescription>{problem}. The last figures stay on the screen, and new ones come by themselves.</AlertDescription>
    </WarningAlert>
  )
}
