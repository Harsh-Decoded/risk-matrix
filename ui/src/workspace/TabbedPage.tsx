// A page in several parts, with a tab for each in the page's toolbar. A part is there only while its tab is picked.
import { useState, type ReactNode } from 'react'
import { Separator } from '@/components/ui/separator'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { PageToolbar } from './PageToolbar'

/** `mark` stands beside the label. */
export type PagePart = { value: string; label: string; mark?: ReactNode; content: ReactNode }

export function TabbedPage({ title, parts }: { title: string; parts: readonly PagePart[] }) {
  const [tab, setTab] = useState(parts[0]?.value)
  return (
    <Tabs value={tab} onValueChange={(v) => setTab(String(v))} className="h-full min-h-0 gap-0">
      <h1 className="sr-only">{title}</h1>
      {parts.length > 1 && (
        <PageToolbar>
          <TabsList aria-label={`Parts of the page ${title}`}>
            {parts.map(({ value, label, mark }) => (
              <TabsTrigger key={value} value={value}>
                {label}
                {mark}
              </TabsTrigger>
            ))}
          </TabsList>
          <Separator orientation="vertical" className="last:hidden" />
        </PageToolbar>
      )}
      {parts.map(({ value, content }) => (
        // the table inside takes the focus, so the panel itself is no stop of the Tab key
        <TabsContent key={value} value={value} tabIndex={-1} className="flex min-h-0 flex-col gap-2 overflow-y-auto p-2">
          {content}
        </TabsContent>
      ))}
    </Tabs>
  )
}
