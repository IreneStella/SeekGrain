import { byLocale, t } from "./i18n";
import type { Category } from "./api";

const CODE_LANGUAGES: [string, string[]][] = [
  ["Python", ["py", "pyw", "pyi"]],
  ["JavaScript", ["js", "mjs", "cjs", "jsx"]],
  ["TypeScript", ["ts", "cts", "tsx"]],
  ["Rust", ["rs"]],
  ["Go", ["go"]],
  ["Java", ["java"]],
  ["Kotlin", ["kt", "kts"]],
  ["C", ["c"]],
  ["C++", ["h", "cc", "cpp", "cxx", "c++", "hpp", "hh", "hxx", "ipp", "ino"]],
  ["C#", ["cs", "csx"]],
  ["Swift", ["swift"]],
  ["Objective-C", ["mm", "m"]],
  ["Ruby", ["rb", "rake", "gemspec"]],
  ["PHP", ["php"]],
  ["Shell", ["sh", "bash", "zsh"]],
  ["Fish", ["fish"]],
  ["R", ["r"]],
  ["SQL", ["sql"]],
  ["PowerShell", ["ps1", "psm1"]],
  ["Perl", ["pl", "pm"]],
  ["Lua", ["lua"]],
  ["Scala", ["scala", "sc"]],
  ["Dart", ["dart"]],
  ["Haskell", ["hs"]],
  ["Elixir", ["ex", "exs"]],
  ["Erlang", ["erl", "hrl"]],
  ["Julia", ["jl"]],
  ["Zig", ["zig"]],
  ["OCaml", ["ml", "mli"]],
  ["F#", ["fs", "fsi", "fsx"]],
  ["Groovy", ["groovy", "gradle"]],
  ["Clojure", ["clj", "cljs", "cljc"]],
  ["Common Lisp", ["lisp", "lsp"]],
  ["Scheme", ["scm", "ss"]],
  ["Emacs Lisp", ["el"]],
  ["Prolog", ["prolog"]],
  ["Elm", ["elm"]],
  ["Gleam", ["gleam"]],
  ["ReScript", ["res", "resi"]],
  ["Idris", ["idr"]],
  ["Ada", ["adb", "ads"]],
  ["D", ["d"]],
  ["Visual Basic", ["vb"]],
  ["AWK", ["awk"]],
  ["Vim script", ["vim"]],
  ["Solidity", ["sol"]],
  ["GLSL", ["glsl", "vert", "frag", "geom", "comp", "tesc", "tese"]],
  ["HLSL", ["hlsl"]],
  ["Assembly", ["asm", "s", "nasm"]],
  ["Nix", ["nix"]],
  ["HCL", ["tf", "tfvars", "hcl"]],
  ["Starlark", ["bzl", "star"]],
  ["Protocol Buffers", ["proto"]],
  ["Thrift", ["thrift"]],
  ["Cap'n Proto", ["capnp"]],
  ["GraphQL", ["graphql", "gql"]],
  ["Rego", ["rego"]],
  ["Batch", ["bat", "cmd"]],
  ["Vue", ["vue"]],
  ["Svelte", ["svelte"]],
  ["CMake", ["cmake"]],
  ["Makefile", ["mk"]],
  ["Ninja", ["ninja"]],
  ["just", ["just"]],
  ["Dockerfile", ["dockerfile"]],
];

export const EXAMPLE_KINDS = byLocale<{ category: Category; label: string; extensions: string[] }[]>(() => ([
  { category: "image", label: t("图片"), extensions: ["jpg", "jpeg", "jfif", "jpe", "png", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif", "avif", "dng", "cr2", "cr3", "nef", "nrw", "arw", "srf", "sr2", "orf", "rw2", "pef", "raf", "srw"] },
  { category: "video", label: t("视频"), extensions: ["mp4", "m4v", "mov", "mkv", "avi", "webm", "3gp", "3g2", "mpg", "mpeg", "mts", "m2ts", "wmv"] },
  { category: "audio", label: t("音频"), extensions: ["mp3", "wav", "wave", "flac", "m4a", "m4b", "aac", "aiff", "aif", "ogg", "opus", "caf", "amr", "wma"] },
  { category: "document", label: t("文档"), extensions: ["pdf", "txt", "md", "markdown", "html", "htm", "xhtml", "docx", "docm", "xlsx", "xlsm", "pptx", "pptm", "ppsx", "odt", "ods", "odp", "pages", "numbers", "key", "rtf", "epub", "dotx", "dotm", "xltx", "xltm", "potx", "potm", "ott", "ots", "otp"] },
  { category: "code", label: t("代码"), extensions: CODE_LANGUAGES.flatMap(([, extensions]) => extensions) },
]));

export const MAX_EXAMPLES = 16;

export const fileNameOf = (path: string) => path.split(/[\\/]/).pop() || path;

const extensionOf = (path: string) => {
  const name = fileNameOf(path);
  return name.includes(".") ? (name.split(".").pop() ?? "").toLowerCase() : "";
};

const CODE_NAMED: Record<string, string> = {
  Makefile: "Makefile", makefile: "Makefile", GNUmakefile: "Makefile", Dockerfile: "Dockerfile", Containerfile: "Dockerfile",
  "CMakeLists.txt": "CMake", "meson.build": "Meson", justfile: "just", Justfile: "just", BUILD: "Starlark", "BUILD.bazel": "Starlark",
  WORKSPACE: "Starlark", Rakefile: "Ruby", Gemfile: "Ruby",
};
const CODE_NAMES = Object.keys(CODE_NAMED);

export function codeLanguageOf(name: string): string | null {
  if (CODE_NAMED[name]) return CODE_NAMED[name];
  const extension = extensionOf(name);
  if (extension === "m") return t("MATLAB 或 Objective-C");
  if (["html", "htm", "xhtml"].includes(extension)) return "HTML";
  return CODE_LANGUAGES.find(([, extensions]) => extensions.includes(extension))?.[0] ?? null;
}

export function categoryOfPath(path: string): Category | null {
  if (CODE_NAMES.includes(fileNameOf(path))) return "code";
  const extension = extensionOf(path);
  return EXAMPLE_KINDS().find((kind) => kind.extensions.includes(extension))?.category ?? null;
}

export function countByKind(paths: string[]): { category: Category; count: number }[] {
  return EXAMPLE_KINDS().map(({ category }) => ({ category, count: paths.filter((path) => categoryOfPath(path) === category).length })).filter(
    ({ count }) => count > 0,
  );
}

export function distinctNames(paths: string[]): string[] {
  const names = paths.map(fileNameOf);
  return paths.map((path, i) => {
    if (names.filter((name) => name === names[i]).length < 2) return names[i];
    const folder = path.split(/[\\/]/).slice(-2, -1)[0];
    return folder ? `${names[i]} (${folder})` : names[i];
  });
}

export function shortName(name: string, max = 34): string {
  if (name.length <= max) return name;
  const dot = name.lastIndexOf(".");
  const extension = dot > 0 && name.length - dot <= 6 ? name.slice(dot) : "";
  return `${name.slice(0, Math.max(1, max - extension.length - 1))}…${extension}`;
}

export function addExamples(current: string[], picked: string[]): string[] {
  return [...new Set([...current, ...picked])].slice(0, MAX_EXAMPLES);
}

export function leftOut(current: string[], picked: string[]): number {
  const fresh = new Set(picked.filter((path) => !current.includes(path)));
  return Math.max(0, current.length + fresh.size - MAX_EXAMPLES);
}

export function limitNotice(left: number): string {
  return t("已略去 {0} 个（最多 {1} 个）", left, MAX_EXAMPLES);
}

const KIND_NAMES = byLocale<Partial<Record<string, string>>>(() => ({ image: t("图片"), video: t("视频"), audio: t("音频"), document: t("文档"), code: t("代码") }));

export function dropHint(supported: string[], unsupported: string[] = [], folders: string[] = [], room = MAX_EXAMPLES): string | null {
  const kinds = countByKind(supported);
  const total = kinds.reduce((sum, kind) => sum + kind.count, 0);
  if (total > 0 && room <= 0) return t("一次最多以 {0} 个文件为样例搜索", MAX_EXAMPLES);
  if (total === 0) {
    if (unsupported.length === 0 && folders.length === 0) return null;
    if (unsupported.length === 0) return t("无法以文件夹为样例搜索");
    if (folders.length > 0) return t("无法以这些文件或文件夹为样例搜索");
    const extensions = new Set(unsupported.map(extensionOf).filter(Boolean));
    if (extensions.size === 1) return t("无法以 .{0} 文件为样例搜索", [...extensions][0]);
    return unsupported.length === 1 ? t("无法以此文件为样例搜索") : t("无法以这些文件为样例搜索");
  }
  const one = kinds[0]?.category;
  const hint = t("松开即以{0}为样例搜索", kinds.length > 1 ? t("这些文件") : (KIND_NAMES()[one] ?? t("这些文件")));
  const skipped = unsupported.length + folders.length;
  const over = Math.max(0, total - room);
  if (over > 0) return t("{0}（超出上限 {1} 个，多出 {2} 个）", hint, MAX_EXAMPLES, over);
  return skipped > 0 ? t("{0}（跳过 {1} 个）", hint, skipped) : hint;
}

export function dropIcon(
  dragged: { supported: string[]; unsupported: string[]; folders?: string[] } | null,
  room = MAX_EXAMPLES,
): Category | "files" | "refuse" | "search" {
  if (!dragged || dragged.supported.length + dragged.unsupported.length + (dragged.folders?.length ?? 0) === 0) return "search";
  const kinds = countByKind(dragged.supported);
  if (kinds.length === 0 || room <= 0) return "refuse";
  return kinds.length > 1 ? "files" : kinds[0].category;
}
