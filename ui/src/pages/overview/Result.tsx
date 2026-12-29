// A gain or a loss, with its sign and its colour.
import { cn } from '@/lib/utils'
import { resultIn, type MoneyUnit } from '@/lib/money'

const colourOf = (value: number) => (value > 0 ? 'text-success' : value < 0 ? 'text-destructive' : 'text-muted-foreground')

export const Result = ({ value, unit, className }: { value: number; unit: MoneyUnit; className?: string }) => (
  <span className={cn('font-mono', colourOf(Math.round(value)), className)}>{resultIn(unit, value)}</span>
)
