// Whom a line of the desk is for: one client, the clients of a broker account, or every client.
import { Field, FieldError, FieldLabel } from '@/components/ui/field'
import { hasNobody, SCOPES, type Scope, type Whom } from '@/lib/deskLines'
import { useBrokerAccountNames, useClientNames } from '@/lib/server/clients'
import { choicesOf, ComboField, SelectField } from './form'

const NAMES = { client: 'Client', broker_account: 'Broker account' }

type Props = {
  /** of the form, and the beginning of the ids of its fields */
  form: string
  whom: Whom
  /** somebody tried to save */
  tried: boolean
  onChange: (whom: Whom) => void
}

export function ScopeFields({ form, whom, tried, onChange }: Props) {
  const clients = useClientNames().data?.clients
  const accounts = useBrokerAccountNames().data?.accounts
  const { scope, code } = whom
  const isMissing = tried && hasNobody(whom)
  return (
    <>
      <Field>
        <FieldLabel htmlFor={`${form}-scope`}>For</FieldLabel>
        <SelectField id={`${form}-scope`} value={scope} options={SCOPES} onValueChange={(to) => onChange({ scope: to as Scope, code: '' })} />
      </Field>
      {scope !== 'everyone' && (
        <Field data-invalid={isMissing || undefined}>
          <FieldLabel>{NAMES[scope]}</FieldLabel>
          <ComboField
            key={scope}
            aria-label={NAMES[scope]}
            value={code}
            options={choicesOf(scope === 'client' ? clients : accounts)}
            onValueChange={(to) => onChange({ scope, code: to })}
          />
          {isMissing && <FieldError>Pick one</FieldError>}
        </Field>
      )}
    </>
  )
}
