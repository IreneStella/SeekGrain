export interface Layout {
  columns: number;
  stride: number;
  gap: number;
}

export interface ResultWindow {
  start: number;
  end: number;
  before: number;
  after: number;
}

// Count only cards returned after validation. At an exact boundary the
// next page may contain nothing but missing files or merged copies.
export function resultPrefix<T>(pages: T[][], columns: number, expanded: boolean, more: boolean) {
  const capacity = columns * 3;
  const loaded = pages.reduce((n, page) => n + page.length, 0);
  const batches: T[][] = [];
  let remaining = capacity;
  if (!expanded) {
    for (const page of pages) {
      if (remaining <= 0) break;
      batches.push(page.length <= remaining ? page : page.slice(0, remaining));
      remaining -= page.length;
    }
  }
  return {
    batches: expanded ? pages : batches,
    loaded,
    canExpand: !expanded && loaded > capacity,
    needPage: !expanded && more && loaded <= capacity,
  };
}

export function resultWindow(count: number, layout: Layout, from: number, to: number, overscan: number): ResultWindow {
  const { columns, stride, gap } = layout;
  const lines = Math.ceil(count / columns);
  if (lines === 0) return { start: 0, end: 0, before: 0, after: 0 };
  const first = Math.min(lines - 1, Math.max(0, Math.floor(from / stride) - overscan));
  const last = Math.max(first, Math.min(lines - 1, Math.floor(to / stride) + overscan));
  return {
    start: first * columns,
    end: Math.min(count, (last + 1) * columns),
    before: first > 0 ? first * stride - gap : 0,
    after: last < lines - 1 ? (lines - last - 1) * stride - gap : 0,
  };
}

export function rowTop(at: number, layout: Layout): number {
  return Math.floor(at / layout.columns) * layout.stride;
}

export type ResultKey = "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown" | "Home" | "End";

export function moveAmong(at: number, key: ResultKey, count: number, columns: number): number | null {
  if (count === 0) return null;
  switch (key) {
    case "Home":
      return 0;
    case "End":
      return count - 1;
    case "ArrowLeft":
      return at > 0 ? at - 1 : null;
    case "ArrowRight":
      return at < count - 1 ? at + 1 : null;
  }
  if (key === "ArrowUp") return at >= columns ? at - columns : null;
  if (at + columns < count) return at + columns;
  return Math.floor(at / columns) < Math.floor((count - 1) / columns) ? count - 1 : null;
}

const TILE_MIN = 148;
const TILE_GAP = 4;
const TILE_PADDING = 6;
const ROW_BESIDE_PICTURE = 6 + 8 + 6 + 18 + 17 + 2 * 2 + TILE_GAP;
export const PANEL_COLUMNS = 2;
const MOST_PANEL_COLUMNS = 4;
export const DEFAULT_PANEL_COLUMNS = 3;
const SCROLLBAR_ROOM = 8;
const PANEL_INSET = TILE_GAP + 2 * TILE_PADDING + SCROLLBAR_ROOM;

export function panelBeside(side: number, track: number): number | null {
  let fits = 0;
  for (let columns = PANEL_COLUMNS; columns <= DEFAULT_PANEL_COLUMNS; columns++) if (panelWidth(track, columns) <= side) fits = columns;
  return fits >= PANEL_COLUMNS ? fits : null;
}

export function panelWidth(track: number, taken: number): number {
  return Math.max(0, taken * (track + TILE_GAP) - PANEL_INSET);
}

export type PanelLayout = "narrow" | "middle" | "wide";

export function panelLayout(width: number): PanelLayout {
  return width >= 560 ? "wide" : width >= 380 ? "middle" : "narrow";
}

export function nearestPanelColumns(width: number, track: number, least: number, most: number): number {
  let nearest = least;
  for (let columns = least; columns <= most; columns++) {
    if (Math.abs(panelWidth(track, columns) - width) < Math.abs(panelWidth(track, nearest) - width)) nearest = columns;
  }
  return nearest;
}

export function panelRoom(width: number): number {
  return width + PANEL_INSET;
}

export function resultColumns(
  width: number,
  fixed?: number,
  wanted = PANEL_COLUMNS,
): { columns: number; track: number; besidePanel: number; taken: number; least: number; most: number; panel: number; room: number } {
  const columns = fixed ?? Math.max(1, Math.floor((width + TILE_GAP) / (TILE_MIN + TILE_GAP)));
  const track = (width - (columns - 1) * TILE_GAP) / columns;
  const most = Math.max(1, Math.min(MOST_PANEL_COLUMNS, columns - PANEL_COLUMNS));
  const least = Math.min(PANEL_COLUMNS, most);
  const taken = Math.max(least, Math.min(most, Math.round(wanted)));
  return {
    columns,
    track,
    besidePanel: Math.max(1, columns - taken),
    taken,
    least,
    most,
    panel: panelWidth(track, taken),
    room: taken * (track + TILE_GAP),
  };
}

export function previewHeight(track: number, pixelRatio: number): number {
  const square = track - 2 * TILE_PADDING;
  const row = Math.ceil((square + ROW_BESIDE_PICTURE) * pixelRatio - 1e-6) / pixelRatio;
  return row - ROW_BESIDE_PICTURE;
}
