import type { LiveText } from "./i18n/liveText";
import { byLocale, t } from "./i18n";
import { useState } from "react";
import { api, errorText, type Category } from "./api";
import { TYPE_ORDER, describeTypes } from "./indexTypes";
import { useIndexedTypes } from "./useIndexedTypes";

type Change = "add" | "remove" | "clear";

export interface TypeQuestion {
  title: string;
  confirmLabel: string;
  danger: boolean;
  paragraphs: string[];
  open: boolean;
}

const UNTOUCHED = byLocale(() => t("文件本身不会被改动。"));

// Audio and code are counted as a whole, not one by one: "it", where images, documents and videos are "them".
const UNCOUNTED: ReadonlySet<Category> = new Set(["audio", "code"]);

function questionFor(type: Category, change: Change): Omit<TypeQuestion, "open"> {
  const words = describeTypes([type]);
  switch (change) {
    case "add":
      return {
        title: t("同时索引{0}？", words),
        confirmLabel: t("索引{0}", words),
        danger: false,
        paragraphs: [t("寻微会在已纳入索引的文件夹中查找{0}，并在后台处理。", words)],
      };
    case "remove":
      return {
        title: t("从索引中移除{0}？", words),
        confirmLabel: t("移除"),
        danger: true,
        paragraphs: [t("索引中的{0}将被移除，重新开启前不会再索引。", words), UNTOUCHED()],
      };
    case "clear":
      return {
        title: t("移除索引中的全部内容？"),
        confirmLabel: t("全部移除"),
        danger: true,
        paragraphs: [t("关闭{0}将移除索引中的全部内容。", words), UNTOUCHED()],
      };
  }
}

const toggled = (types: Category[], type: Category) =>
  TYPE_ORDER.filter((each) => (each === type ? !types.includes(type) : types.includes(each)));

export function useTypeChoice({
  active,
  nothingIndexed,
  onChanged,
  onError,
}: {
  active: boolean;
  nothingIndexed: boolean;
  onChanged: () => Promise<void>;
  onError: (message: LiveText) => void;
}) {
  const indexed = useIndexedTypes(active);
  const [asking, setAsking] = useState<{ type: Category; change: Change; open: boolean } | null>(null);

  const change = async (types: Category[]) => {
    try {
      await indexed.set(types);
      await onChanged();
    } catch (e) {
      onError(() => t("无法更改要索引的文件类型。{0}", errorText(e)));
    }
  };

  const toggle = async (type: Category) => {
    const types = indexed.types;
    if (types === null) return;
    const next = toggled(types, type);
    if (nothingIndexed) return void change(next);
    if (types.includes(type)) {
      if (next.length === 0) return setAsking({ type, change: "clear", open: true });
      if ((await api.countIndexedOfType(type).catch(() => -1)) === 0) return void change(next);
      return setAsking({ type, change: "remove", open: true });
    }
    setAsking({ type, change: "add", open: true });
  };

  const answer = (yes: boolean) => {
    if (yes && asking && indexed.types) void change(toggled(indexed.types, asking.type));
    setAsking((now) => now && { ...now, open: false });
  };

  const question: TypeQuestion | null = asking && { ...questionFor(asking.type, asking.change), open: asking.open };
  return { types: indexed.types, toggle, question, answer };
}
