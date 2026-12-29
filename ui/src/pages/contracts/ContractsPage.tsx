// What the exchanges trade: the contracts of any loaded day, and the margin of one lot of those of the present day. Both
// parts search with the same words.
import { useState } from 'react'
import { TabbedPage } from '@/workspace/TabbedPage'
import { ContractsTab } from './ContractsTab'
import { LotMarginsTab } from './LotMarginsTab'

export function ContractsPage() {
  const [text, setText] = useState('')
  return (
    <TabbedPage
      title="Contracts"
      parts={[
        { value: 'contracts', label: 'Contracts', content: <ContractsTab text={text} onText={setText} /> },
        { value: 'lots', label: 'Margin per lot', content: <LotMarginsTab text={text} onText={setText} /> },
      ]}
    />
  )
}
