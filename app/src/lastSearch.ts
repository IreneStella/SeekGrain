
export const KEEP_LAST_SEARCH_MS = 5 * 60_000;

export type Clock = { wall: () => number; monotonic: () => number };

const realClock: Clock = { wall: () => Date.now(), monotonic: () => performance.now() };

export class LastSearch {
  private kept: { words: string; wall: number; monotonic: number } | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(
    private readonly clock: Clock = realClock,
    private readonly keepMs = KEEP_LAST_SEARCH_MS,
  ) {}

  /** The widget was hidden with these words typed; nothing typed keeps nothing. */
  keep(words: string) {
    this.forget();
    const trimmed = words.trim();
    if (!trimmed) return;
    this.kept = { words: trimmed, wall: this.clock.wall(), monotonic: this.clock.monotonic() };
    this.timer = setTimeout(() => this.forget(), this.keepMs);
  }

  /** The words to start with as the widget comes back ("" when none, or too old). Taken: kept no longer. */
  take(): string {
    const kept = this.kept;
    this.forget();
    if (!kept) return "";
    const wall = this.clock.wall() - kept.wall;
    const monotonic = this.clock.monotonic() - kept.monotonic;
    // A wall clock set back gives no age to trust: dropped.
    return wall >= 0 && wall < this.keepMs && monotonic < this.keepMs ? kept.words : "";
  }

  forget() {
    clearTimeout(this.timer);
    this.timer = undefined;
    this.kept = null;
  }

  /** Whether any words are held now (for tests). */
  holds(): boolean {
    return this.kept !== null;
  }
}
