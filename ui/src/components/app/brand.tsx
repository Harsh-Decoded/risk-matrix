// The mark and the name of the product: at the top of the sidebar (the name hides while the sidebar shows icons only), and
// in the top bar while the sidebar is hidden.
import { LOGO, PRODUCT } from '@/lib/brand'

export function AppBrand({ place }: { place: 'sidebar' | 'bar' }) {
  if (place === 'bar')
    return (
      <span className="flex shrink-0 items-center gap-2">
        <img src={LOGO} alt="" className="size-6" />
        <span className="text-sm font-medium">{PRODUCT}</span>
      </span>
    )
  return (
    <div className="flex items-center gap-2 p-1 group-data-[collapsible=icon]:justify-center group-data-[collapsible=icon]:p-0">
      <img src={LOGO} alt="" className="size-8 shrink-0" />
      <span className="truncate text-sm font-medium group-data-[collapsible=icon]:hidden">{PRODUCT}</span>
    </div>
  )
}
