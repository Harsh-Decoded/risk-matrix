// A short list of clients. Each line opens the client.
import type { ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Note } from '@/components/app/text'
import { clientWindow } from '@/lib/clientWindow'
import type { ClientRow } from '@/lib/live/rows'

type Props = { title: string; description: string; clients: readonly ClientRow[]; figure: (c: ClientRow) => ReactNode; empty: string }

export const ClientsCard = ({ title, description, clients, figure, empty }: Props) => (
  <Card>
    <CardHeader>
      <CardTitle>{title}</CardTitle>
      <CardDescription>{description}</CardDescription>
    </CardHeader>
    <CardContent>
      {clients.length === 0 ? (
        <Note>{empty}</Note>
      ) : (
        <ul className="-mx-2 flex flex-col">
          {clients.map((client) => (
            <li key={client.code}>
              <Button variant="ghost" className="w-full justify-between gap-4 px-2 font-normal" onClick={() => clientWindow.open(client.code)}>
                <span className="truncate">
                  {client.code} <span className="text-muted-foreground">{client.name}</span>
                </span>
                {figure(client)}
              </Button>
            </li>
          ))}
        </ul>
      )}
    </CardContent>
  </Card>
)
