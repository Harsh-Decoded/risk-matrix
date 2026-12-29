// How the user stands, and what an administrator can do about it: set a password, unlock, sign out, disable or enable.
// Signing out and disabling are not offered for the own user; the server refuses them too.
import { useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { Item, ItemActions, ItemContent, ItemDescription, ItemGroup, ItemTitle } from '@/components/ui/item'
import { StatusBadge } from '@/components/app/badges'
import { ConfirmDialog } from '@/components/app/ConfirmDialog'
import { ErrorState } from '@/components/app/states'
import { InlineStat } from '@/components/app/text'
import { fmtInt, fmtTime } from '@/lib/format'
import type { UserLine } from '@/lib/server/types'
import { toast } from '@/lib/toast'
import { changeUser, useUsersChange } from './data'
import { PasswordDialog } from './PasswordDialog'
import { STATE_LABEL, STATE_TONE, userState } from './rules'

type Step = 'unlock' | 'sign_out' | 'disable' | 'enable'

const DONE: Record<Step, { title: string; body: string }> = {
  unlock: { title: 'is unlocked', body: 'The user can sign in again now.' },
  sign_out: { title: 'is signed out', body: 'Every session of the user has ended.' },
  disable: { title: 'is disabled', body: 'The user is signed out and cannot sign in.' },
  enable: { title: 'is enabled', body: 'The user can sign in again.' },
}

/** Unlocking harms nobody, so it is done without asking. */
const QUESTION: Record<Exclude<Step, 'unlock'>, { verb: string; title: (name: string) => string; body: string }> = {
  sign_out: { verb: 'Sign out', title: (name) => `Sign ${name} out now?`, body: 'Every session of this user ends at once. They can sign in again with their password.' },
  disable: { verb: 'Disable', title: (name) => `Disable ${name}?`, body: 'The user is signed out at once and cannot sign in until somebody enables them again.' },
  enable: { verb: 'Enable', title: (name) => `Enable ${name}?`, body: 'The user can sign in again with their password.' },
}

const PASSWORD_BUTTON = 'user-security-password'
const NOT_SELF = 'Not possible for your own user.'

function Line({ title, children, action }: { title: string; children: ReactNode; action: ReactNode }) {
  return (
    <Item variant="outline">
      <ItemContent>
        <ItemTitle>{title}</ItemTitle>
        <ItemDescription>{children}</ItemDescription>
      </ItemContent>
      <ItemActions>{action}</ItemActions>
    </Item>
  )
}

export function SecurityTab({ user, isSelf }: { user: UserLine; isSelf: boolean }) {
  const [isTyping, setIsTyping] = useState(false)
  const [asked, setAsked] = useState<Exclude<Step, 'unlock'> | null>(null)
  const state = userState(user)
  const change = useUsersChange(
    (step: Step) => changeUser(user, step),
    (_, step) => {
      setAsked(null)
      // the line of the lock has gone, and the focus with it
      if (step === 'unlock') document.getElementById(PASSWORD_BUTTON)?.focus()
      toast.push({ tone: 'info', title: `${user.username} ${DONE[step].title}`, body: DONE[step].body })
    },
  )
  const question = asked && QUESTION[asked]

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-1" role="group" aria-label="State of the user">
        <StatusBadge tone={STATE_TONE[state]}>{STATE_LABEL[state]}</StatusBadge>
        {state === 'locked' && <InlineStat label="Locked until">{fmtTime(user.locked_until)}</InlineStat>}
        <InlineStat label="Open sessions">{fmtInt(user.sessions)}</InlineStat>
        <InlineStat label="Last sign-in">{user.signed_in_at ? fmtTime(user.signed_in_at) : 'Never'}</InlineStat>
      </div>
      {!asked && <ErrorState error={change.error} what="That did not work" />}
      <ItemGroup>
        <Line
          title="Password"
          action={
            <Button id={PASSWORD_BUTTON} variant="outline" size="sm" onClick={() => setIsTyping(true)}>
              Set password
            </Button>
          }
        >
          {isSelf ? 'Set a new password. It ends this session too: sign in again with the new one.' : 'Set a new password and tell the user. It also unlocks the user and signs them out.'}
        </Line>
        {state === 'locked' && (
          <Line
            title="Locked after wrong passwords"
            action={
              <Button variant="outline" size="sm" disabled={change.isPending} onClick={() => change.mutate('unlock')}>
                Unlock
              </Button>
            }
          >
            The lock ends by itself at {fmtTime(user.locked_until)}. Unlock lets the user try again now.
          </Line>
        )}
        <Line
          title="Sign out"
          action={
            <Button variant="outline" size="sm" disabled={isSelf || user.sessions === 0} onClick={() => setAsked('sign_out')}>
              Sign out now
            </Button>
          }
        >
          {isSelf ? NOT_SELF : 'Ends every session of the user at once, on every computer.'}
        </Line>
        {user.is_disabled ? (
          <Line
            title="Disabled"
            action={
              <Button variant="outline" size="sm" onClick={() => setAsked('enable')}>
                Enable
              </Button>
            }
          >
            The user cannot sign in. Enable lets them sign in again with their password.
          </Line>
        ) : (
          <Line
            title="Disable"
            action={
              <Button variant="destructive" size="sm" disabled={isSelf} onClick={() => setAsked('disable')}>
                Disable
              </Button>
            }
          >
            {isSelf ? NOT_SELF : 'The user is signed out and cannot sign in until somebody enables them again. Nothing is deleted.'}
          </Line>
        )}
      </ItemGroup>
      {isTyping && <PasswordDialog user={user} onClose={() => setIsTyping(false)} />}
      {question && (
        <ConfirmDialog
          open
          onOpenChange={(open) => !open && setAsked(null)}
          title={question.title(user.display_name)}
          action={question.verb}
          destructive={asked === 'disable'}
          pending={change.isPending}
          onConfirm={() => change.mutate(asked)}
        >
          {question.body}
          <ErrorState error={change.error} what="That did not work" />
        </ConfirmDialog>
      )}
    </div>
  )
}
