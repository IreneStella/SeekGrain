import { useCallback, useState } from "react";
import { useLanguage } from "./index";

// Keep the original arguments until render, so visible notices survive a language change.
// Raw OS/third-party diagnostics remain verbatim strings.
export type LiveText = string | (() => string) | null;
export const resolveText = (text: LiveText): string | null => typeof text === "function" ? text() : text;

export function useLiveText(): [string | null, (text: LiveText) => void] {
  useLanguage();
  const [text, store] = useState<LiveText>(null);
  const set = useCallback((next: LiveText) => store(() => next), []);
  return [resolveText(text), set];
}
