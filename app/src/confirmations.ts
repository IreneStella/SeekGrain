import { locale, t } from "./i18n";
import { api } from "./api";
import { formatFiles } from "./format";
import { nameOf } from "./paths";

export type Confirmation = "indexAll" | "removeFromIndex" | "stopIndexing" | "excludeFromIndex" | "indexFolderInstead";

export interface ConfirmationText {
  title: string;
  confirmLabel: string;
  danger: boolean;
  stopsIndexing: boolean;
  message: string[];
  run: () => Promise<void>;
  alternative?: { label: string; run: () => Promise<void> };
  noCancel?: boolean;
}

export interface ConfirmContext {
  paths: string[];
  withData: number;
  files: number;
  stops: boolean;
  folder: string;
  completing: boolean;
  everything: boolean;
}

export const CONFIRMATIONS: Record<Confirmation, (subject: string, context: ConfirmContext) => ConfirmationText> = {
  indexAll: () => ({
    title: t("索引所有文件？"),
    confirmLabel: t("索引"),
    danger: false,
    stopsIndexing: false,
    message: [
      t("寻微不提供一键索引整个用户文件夹。"),
      t("请逐个选择需要搜索的文件夹。"),
    ],
    run: () => Promise.reject(new Error(t("寻微不提供一键索引整个用户文件夹，请选择具体的文件夹。"))),
  }),
  removeFromIndex: (subject, { paths, stops, files }) => ({
    title: t("从索引中移除{0}？", subject),
    confirmLabel: t("移除"),
    danger: true,
    stopsIndexing: stops,
    message: [
      files > 0
        ? t("将从索引中移除{0}，以及从中索引的 {1}。文件本身不会被改动。", subject, formatFiles(files))
        : t("将从索引中移除{0}。文件本身不会被改动。", subject),
    ],
    run: () => api.removeFromIndex(paths),
  }),
  stopIndexing: (subject, { paths, files }) => ({
    title: t("停止索引{0}？", subject),
    confirmLabel: t("停止并移除"),
    danger: true,
    stopsIndexing: true,
    message: [
      t("已从中索引的 {0}将从索引中移除。文件本身不会被改动。", formatFiles(files)),
    ],
    run: () => api.removeFromIndex(paths),
  }),
  excludeFromIndex: (subject, { paths, withData, stops }) => ({
    title: t("排除{0}？", subject),
    confirmLabel: t("排除"),
    danger: true,
    stopsIndexing: stops,
    message: [
      t("今后{0}将不再纳入索引。", subject) +
        (withData >= paths.length
          ? t("已索引的内容将被移除。")
          : t("其中 {0} 项已索引的内容将被移除。", withData)),
    ],
    run: () => api.excludeFromIndex(paths),
  }),
  indexFolderInstead: (_, { paths, folder, completing, everything: all }) => {
    const name = nameOf(folder);
    return {
      title: t("改为索引“{0}”？", name),
      confirmLabel: t("索引整个文件夹"),
      danger: false,
      stopsIndexing: false,
      noCancel: true,
      message: [
        all
          ? t("你选中了“{0}”中的全部内容。索引整个文件夹会涵盖这些内容，以及以后放入其中的文件。", name)
          : t("你在“{0}”中选中了 {1} 项。索引整个文件夹会涵盖这些和其中的其他内容，以及以后放入其中的文件。", name, paths.length.toLocaleString(locale())),
      ],
      run: () => (completing ? api.addToIndex(paths, folder) : api.addToIndex([folder])),
      alternative: { label: paths.length === 1 ? t("仅此一项") : t("仅这 {0} 项", paths.length.toLocaleString(locale())), run: () => api.addToIndex(paths) },
    };
  },
};
