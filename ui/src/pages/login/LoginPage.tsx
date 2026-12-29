// Sign-in: the name of the product with a moving tape, and the form beside it. The server's own words say why it refused,
// for example until when a user is locked. Whoever was sent here by an ended session reads that above the form and goes
// back to the same page after signing in.
import { useState, type FormEvent, type KeyboardEvent } from 'react'
import { useNavigate, useSearch } from '@tanstack/react-router'
import { EyeIcon, EyeOffIcon, LogOutIcon, PauseIcon, PlayIcon } from 'lucide-react'
import { AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Field, FieldGroup, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupInput } from '@/components/ui/input-group'
import { Spinner } from '@/components/ui/spinner'
import { Toggle } from '@/components/ui/toggle'
import { StatusBadge } from '@/components/app/badges'
import { ErrorState } from '@/components/app/states'
import { WarningAlert } from '@/components/app/surfaces'
import { LOGO, PRODUCT } from '@/lib/brand'
import { safeRedirect } from '@/lib/redirect'
import { session } from '@/lib/server/api'
import { MarketTape } from './MarketTape'

function Stage() {
  const [isPaused, setIsPaused] = useState(false)
  return (
    <section aria-label={PRODUCT} className="group/stage relative flex min-h-56 flex-col overflow-clip bg-sidebar lg:min-h-0">
      <MarketTape paused={isPaused} className="absolute inset-x-0 bottom-0 h-2/3" />
      <div className="relative flex flex-col gap-3 p-6 lg:p-12">
        <img src={LOGO} alt="" className="size-10 lg:size-12" />
        <p className="text-4xl font-medium text-foreground lg:text-6xl">{PRODUCT}</p>
      </div>
      <div className="relative mt-auto flex justify-end px-6 pb-4 lg:px-12 lg:pb-8">
        <Toggle size="sm" aria-label="Pause the moving tape" pressed={isPaused} onPressedChange={setIsPaused}>
          {isPaused ? <PlayIcon /> : <PauseIcon />}
        </Toggle>
      </div>
    </section>
  )
}

export function LoginPage() {
  const navigate = useNavigate()
  const search = useSearch({ strict: false }) as { redirect?: string }
  const [username, setUsername] = useState('')
  const [password, setPassword] = useState('')
  const [isShown, setIsShown] = useState(false)
  const [hasCaps, setHasCaps] = useState(false)
  const [error, setError] = useState<unknown>(null)
  const [isBusy, setIsBusy] = useState(false)
  // read once, because signing in forgets it
  const [hasEnded] = useState(() => session.hasEnded())

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    if (isBusy) return
    setIsBusy(true)
    setError(null)
    try {
      await session.signIn(username, password)
      // replaced, so Back on the first page does not lead to this form again
      await navigate({ to: safeRedirect(search.redirect), replace: true })
    } catch (problem) {
      setError(problem)
      document.getElementById('login-password')?.focus()
    } finally {
      setIsBusy(false)
    }
  }
  const onKey = (e: KeyboardEvent) => setHasCaps(e.getModifierState('CapsLock'))

  return (
    <main className="grid h-full overflow-auto bg-card lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
      <Stage />
      <div className="flex flex-col px-6 py-10 lg:px-12">
        <div className="mx-auto flex w-full max-w-sm flex-col gap-6 lg:my-auto">
          <h1 className="text-2xl font-medium">Sign in</h1>
          {hasEnded && (
            <WarningAlert role="status">
              <LogOutIcon />
              <AlertTitle>Your session has ended</AlertTitle>
              <AlertDescription>Sign in again to go on where you were.</AlertDescription>
            </WarningAlert>
          )}
          <form onSubmit={submit}>
            <FieldGroup>
              <Field>
                <FieldLabel htmlFor="login-username">User name</FieldLabel>
                <Input id="login-username" autoFocus autoComplete="username" value={username} onChange={(e) => setUsername(e.target.value)} required />
              </Field>
              <Field data-invalid={!!error || undefined}>
                <FieldLabel htmlFor="login-password">Password</FieldLabel>
                <InputGroup>
                  <InputGroupInput
                    id="login-password"
                    type={isShown ? 'text' : 'password'}
                    autoComplete="current-password"
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                    onKeyDown={onKey}
                    onKeyUp={onKey}
                    aria-invalid={!!error || undefined}
                    aria-describedby={hasCaps ? 'login-caps' : undefined}
                    required
                  />
                  <InputGroupAddon align="inline-end">
                    <InputGroupButton size="icon-xs" aria-label={isShown ? 'Hide the password' : 'Show the password'} aria-pressed={isShown} onClick={() => setIsShown((v) => !v)}>
                      {isShown ? <EyeOffIcon /> : <EyeIcon />}
                    </InputGroupButton>
                  </InputGroupAddon>
                </InputGroup>
                {hasCaps && (
                  <StatusBadge id="login-caps" role="status" tone="warning">
                    Caps Lock is on
                  </StatusBadge>
                )}
              </Field>
              <ErrorState error={error} what="You are not signed in" />
              <Button type="submit" size="lg" disabled={isBusy}>
                {isBusy && <Spinner data-icon="inline-start" />}
                Sign in
              </Button>
            </FieldGroup>
          </form>
        </div>
      </div>
    </main>
  )
}
