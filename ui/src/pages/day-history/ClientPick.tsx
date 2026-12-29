// One client or all of them, and their names for the tables.
import { useMemo } from 'react'
import { choicesOf, ComboField } from '@/components/app/form'
import { useClientNames } from '@/lib/server/clients'

export function useNames(): ReadonlyMap<string, string> {
  const { data } = useClientNames()
  return useMemo(() => new Map((data?.clients ?? []).map((c) => [c.code, c.name])), [data])
}

export function ClientPick({ value, onPick }: { value: string; onPick: (client: string) => void }) {
  const { data } = useClientNames()
  const choices = useMemo(() => choicesOf(data?.clients), [data])
  return <ComboField value={value} options={choices} onValueChange={onPick} placeholder="All clients" aria-label="Client" />
}
