// Long messages of the server come packed. Opening one takes a moment, and what comes meanwhile has to wait for it.

const unpacked = (packed: Blob) => new Response(packed.stream().pipeThrough(new DecompressionStream('deflate-raw'))).text()

/** Hands every message on as text, in the order in which they came. One that was not packed goes on at once. */
export class InOrder {
  private readonly waiting: (string | Blob)[] = []
  private isBusy = false

  constructor(
    private readonly hand: (text: string) => void,
    /** a message is damaged, so what follows it makes no sense */
    private readonly broken: () => void,
  ) {}

  take(message: string | Blob): void {
    this.waiting.push(message)
    if (!this.isBusy) void this.empty()
  }

  private async empty(): Promise<void> {
    this.isBusy = true
    for (let next = this.waiting.shift(); next !== undefined; next = this.waiting.shift()) {
      const text = typeof next === 'string' ? next : await unpacked(next).catch(() => null)
      if (text === null) {
        this.waiting.length = 0
        this.broken()
      } else this.hand(text)
    }
    this.isBusy = false
  }
}
