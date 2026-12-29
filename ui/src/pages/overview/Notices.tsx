// Why the figures may not be the whole truth, each with the page that shows more. Nothing when all is well.
import { OctagonAlertIcon, TriangleAlertIcon } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Item, ItemActions, ItemContent, ItemGroup, ItemMedia, ItemTitle } from '@/components/ui/item'
import { workspace } from '@/workspace/controller'
import type { Notice } from './rules'

export function Notices({ notices }: { notices: readonly Notice[] }) {
  if (notices.length === 0) return null
  return (
    <ItemGroup className="grid gap-2 lg:grid-cols-2" aria-label="What is missing">
      {notices.map(({ text, isBad, page, pageName }) => (
        <Item key={text} role="listitem" variant="outline" size="xs" className="bg-card">
          <ItemMedia className={isBad ? 'text-destructive' : 'text-warning'}>{isBad ? <OctagonAlertIcon className="size-4" /> : <TriangleAlertIcon className="size-4" />}</ItemMedia>
          <ItemContent>
            <ItemTitle className="line-clamp-none">{text}</ItemTitle>
          </ItemContent>
          <ItemActions>
            <Button variant="outline" size="sm" onClick={() => workspace.open(page)}>
              Open {pageName}
            </Button>
          </ItemActions>
        </Item>
      ))}
    </ItemGroup>
  )
}
