// A new password, typed twice, with its rule below and a button to show it. What is wrong is said only after the form
// was sent once, so nobody is interrupted while typing.
import { useState } from 'react'
import { EyeIcon, EyeOffIcon } from 'lucide-react'
import { Field, FieldDescription, FieldError, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupInput } from '@/components/ui/input-group'
import { PASSWORD_HINT, passwordProblems } from './rules'

export type TypedPassword = { password: string; again: string }
export const NO_PASSWORD: TypedPassword = { password: '', again: '' }

/** The box to go to first, or null when both are fine. */
export function wrongPasswordBox(id: string, { password, again }: TypedPassword): string | null {
  const problems = passwordProblems(password, again)
  if (problems.password) return `${id}-password`
  return problems.again && `${id}-again`
}

export function PasswordFields({
  id,
  value,
  onChange,
  tried,
}: {
  /** start of the ids of the boxes */
  id: string
  value: TypedPassword
  onChange: (value: TypedPassword) => void
  tried: boolean
}) {
  const [isShown, setIsShown] = useState(false)
  const problems = passwordProblems(value.password, value.again)
  const first = tried && problems.password
  const second = tried && !problems.password && problems.again
  const type = isShown ? 'text' : 'password'
  return (
    <>
      <Field data-invalid={!!first || undefined}>
        <FieldLabel htmlFor={`${id}-password`}>Password</FieldLabel>
        <InputGroup>
          <InputGroupInput
            id={`${id}-password`}
            type={type}
            autoComplete="new-password"
            value={value.password}
            onChange={(e) => onChange({ ...value, password: e.target.value })}
            aria-invalid={!!first || undefined}
            aria-describedby={`${id}-password-hint`}
            required
          />
          <InputGroupAddon align="inline-end">
            <InputGroupButton size="icon-xs" aria-label={isShown ? 'Hide the password' : 'Show the password'} aria-pressed={isShown} onClick={() => setIsShown((v) => !v)}>
              {isShown ? <EyeOffIcon /> : <EyeIcon />}
            </InputGroupButton>
          </InputGroupAddon>
        </InputGroup>
        <FieldDescription id={`${id}-password-hint`}>{PASSWORD_HINT}</FieldDescription>
        {first && <FieldError>{first}</FieldError>}
      </Field>
      <Field data-invalid={!!second || undefined}>
        <FieldLabel htmlFor={`${id}-again`}>Password again</FieldLabel>
        <Input
          id={`${id}-again`}
          type={type}
          autoComplete="new-password"
          value={value.again}
          onChange={(e) => onChange({ ...value, again: e.target.value })}
          aria-invalid={!!second || undefined}
          required
        />
        {second && <FieldError>{second}</FieldError>}
      </Field>
    </>
  )
}
