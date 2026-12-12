import { useEffect, useState } from "react";
import { api } from "../api";
import styles from "./CodeThumb.module.css";

const kept = new Map<string, string[] | null>();
const MOST = 400;
const PLAIN = /\.(txt|md|markdown|log|csv|tsv|ini|cfg|conf)$/i;

export const isPlainText = (name: string) => PLAIN.test(name);

export function TextThumb({ path, modified }: { path: string; modified: number }) {
  const key = `${path}\n${modified}`;
  const [lines, setLines] = useState<string[] | null | undefined>(() => kept.get(key));
  useEffect(() => {
    if (kept.has(key)) {
      setLines(kept.get(key));
      return;
    }
    let live = true;
    api.textPeek(path).then(
      (found) => {
        if (kept.size >= MOST) kept.delete(kept.keys().next().value!);
        const shown = found.length > 0 ? found : null;
        kept.set(key, shown);
        if (live) setLines(shown);
      },
      () => {
        kept.set(key, null);
        if (live) setLines(null);
      },
    );
    return () => {
      live = false;
    };
  }, [key, path]);
  if (!lines) return null;
  return (
    <span className={`${styles.thumb} ${styles.prose}`} aria-hidden>
      {lines.map((line, i) => (
        <span key={i} className={styles.line}>
          {line}
          {"\n"}
        </span>
      ))}
    </span>
  );
}
