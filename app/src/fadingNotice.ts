import { useCallback, useEffect, useRef, useState } from "react";


export const NOTICE_MS = 4000;

export interface Notice<T> {
  /** Grows with every notice shown, so a late timer or callback can tell it is about an older one. */
  id: number;
  value: T;
  /** Needs attention: stays until closed or replaced by the next notice. */
  stays: boolean;
}

/**
 * The timing of one place's notices, apart from React so that it can be tested: `show` replaces whatever is shown
 * and (re)starts the timer of a plain notice; `close` takes the current one away; `dispose` stops for good (the
 * component is gone), after which nothing is reported any more.
 */
export class FadingNotice<T> {
  private timer: ReturnType<typeof setTimeout> | null = null;
  private last = 0;
  private current: Notice<T> | null = null;
  private gone = false;

  constructor(
    private readonly changed: (notice: Notice<T> | null) => void,
    private readonly ms: number = NOTICE_MS,
  ) {}

  show(value: T, stays: boolean): number {
    if (this.gone) return this.last;
    this.stop();
    const notice = { id: ++this.last, value, stays };
    this.current = notice;
    this.changed(notice);
    if (!stays) {
      this.timer = setTimeout(() => {
        this.timer = null;
        if (this.current?.id === notice.id) this.close();
      }, this.ms);
    }
    return notice.id;
  }

  /** Takes the shown notice away; with `id`, only if that one is still the one shown. */
  close(id?: number) {
    if (this.gone || this.current === null || (id !== undefined && this.current.id !== id)) return;
    this.stop();
    this.current = null;
    this.changed(null);
  }

  
  get shown(): Notice<T> | null {
    return this.current;
  }

  /** The id the next notice will have: work started now can check it is still the latest when it ends. */
  get latest(): number {
    return this.last;
  }

  dispose() {
    this.stop();
    this.gone = true;
    this.current = null;
  }

  /** In use again (React may unmount and mount the same component, as StrictMode does in development). */
  revive() {
    this.gone = false;
  }

  private stop() {
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = null;
  }
}

/** The notice now and the controller, for a component; disposed when the component goes. */
export function useFadingNotice<T>(ms: number = NOTICE_MS) {
  const [notice, setNotice] = useState<Notice<T> | null>(null);
  const controller = useRef<FadingNotice<T> | null>(null);
  if (controller.current === null) controller.current = new FadingNotice<T>(setNotice, ms);
  useEffect(() => {
    const own = controller.current;
    own?.revive();
    return () => own?.dispose();
  }, []);
  const show = useCallback((value: T, stays: boolean) => controller.current!.show(value, stays), []);
  const close = useCallback((id?: number) => controller.current!.close(id), []);
  const shown = useCallback(() => controller.current!.shown, []);
  return { notice, show, close, shown };
}
