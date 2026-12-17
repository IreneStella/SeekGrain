import type { Category } from "./api";
import { cleanQuery } from "./cleanQuery";

export interface Period {
  label: string;
  month: Month;
  start: number;
  end: number;
}

export interface Understood {
  fileType: Category | null;
  from: Period | null;
  to: Period | null;
  text: string;
  fileTypeWords: string[];
  dateWords: string[];
  language: string | null;
  project: string | null;
  tests: true | null;
  
  aboutDates: { words: string[]; from: Period | null; to: Period | null } | null;
}

const NOTHING: Understood = { fileType: null, from: null, to: null, text: "", fileTypeWords: [], dateWords: [], language: null, project: null, tests: null, aboutDates: null };

const LANGUAGE_WORDS: Record<string, string> = {
  python: "Python", py: "Python", javascript: "JavaScript", js: "JavaScript", node: "JavaScript", typescript: "TypeScript", ts: "TypeScript",
  rust: "Rust", go: "Go", golang: "Go", java: "Java", kotlin: "Kotlin", c: "C", "c++": "C++", cpp: "C++", "c#": "C#", csharp: "C#",
  swift: "Swift", "objective-c": "Objective-C", objc: "Objective-C", ruby: "Ruby", php: "PHP", shell: "Shell", bash: "Shell", zsh: "Shell",
  r: "R", sql: "SQL", powershell: "PowerShell", perl: "Perl", lua: "Lua", scala: "Scala", dart: "Dart", haskell: "Haskell", elixir: "Elixir",
  erlang: "Erlang", julia: "Julia", zig: "Zig", ocaml: "OCaml", "f#": "F#", fsharp: "F#", groovy: "Groovy", clojure: "Clojure",
  lisp: "Common Lisp", scheme: "Scheme", elisp: "Emacs Lisp", prolog: "Prolog", elm: "Elm", gleam: "Gleam", rescript: "ReScript",
  idris: "Idris", ada: "Ada", vb: "Visual Basic", awk: "AWK", vimscript: "Vim script", solidity: "Solidity", glsl: "GLSL", hlsl: "HLSL",
  assembly: "Assembly", asm: "Assembly", nix: "Nix", terraform: "HCL", hcl: "HCL", starlark: "Starlark", bazel: "Starlark",
  protobuf: "Protocol Buffers", proto: "Protocol Buffers", thrift: "Thrift", graphql: "GraphQL", rego: "Rego", batch: "Batch", vue: "Vue",
  svelte: "Svelte", html: "HTML", cmake: "CMake", makefile: "Makefile", ninja: "Ninja", dockerfile: "Dockerfile", meson: "Meson", matlab: "MATLAB",
};

const CODE_NOUNS = "code|script|scripts|function|functions|file|files|program|programs|class|classes|method|methods|module|modules|project|projects|source";
let codeProjects: string[] = [];
export function setCodeProjects(names: string[]) {
  codeProjects = names;
}

const escapeRegExp = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

function readCode(query: string, ignored: Set<string>): { language: string | null; project: string | null; tests: true | null; spans: [number, number][] } {
  const lower = query.toLowerCase();
  const spans: [number, number][] = [];
  const end = "(?=$|[\\s,.;:!?])";
  // No lookbehind: macOS 13's WebKit doesn't support it.
  const start = "(?:^|\\s)";
  const at = (match: RegExpExecArray) => match.index + (/^\s/.test(match[0]) ? 1 : 0);
  const names = Object.keys(LANGUAGE_WORDS).sort((a, b) => b.length - a.length).map(escapeRegExp).join("|");
  let language: string | null = null;
  const before = new RegExp(`${start}(?:written in|in|using)\\s+(${names})${end}`).exec(lower);
  const named = before ?? new RegExp(`${start}(${names})\\s+(?:${CODE_NOUNS})${end}`).exec(lower);
  if (named && !ignored.has(named[1])) {
    language = LANGUAGE_WORDS[named[1]];
    const from = at(named);
    spans.push(before ? [from, named.index + named[0].length] : [lower.indexOf(named[1], from), lower.indexOf(named[1], from) + named[1].length]);
  }
  let project: string | null = null;
  for (const name of [...codeProjects].sort((a, b) => b.length - a.length)) {
    const said = new RegExp(`${start}(?:in|from)\\s+(${escapeRegExp(name.toLowerCase())})${end}`).exec(lower);
    if (said && !ignored.has(said[1])) {
      project = name;
      spans.push([at(said), said.index + said[0].length]);
      break;
    }
  }
  let tests: true | null = null;
  const tested = new RegExp(`${start}(?:in\\s+(?:the\\s+)?tests|only\\s+tests|tests\\s+only|test\\s+files?|unit\\s+tests)${end}`).exec(lower);
  if (tested && !ignored.has("tests")) {
    tests = true;
    spans.push([at(tested), tested.index + tested[0].length]);
  }
  return { language, project, tests, spans };
}

interface Token {
  word: string;
  start: number;
  end: number;
}

interface Span {
  start: number;
  end: number;
}

export type Month = number;

export const monthOf = (year: number, month: number): Month => year * 12 + month;
const dateToMonth = (date: Date): Month => monthOf(date.getFullYear(), date.getMonth());

export const MONTH_LABELS = ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"];

function period(month: Month): Period {
  const year = Math.floor(month / 12);
  const number = month - year * 12;
  return {
    label: `${year}年${MONTH_LABELS[number]}`,
    month,
    start: new Date(year, number, 1).getTime(),
    end: new Date(year, number + 1, 1).getTime(),
  };
}

function tokenize(query: string): Token[] {
  const tokens: Token[] = [];
  const chunk = /[^\s,;]+/g;
  for (let match = chunk.exec(query); match; match = chunk.exec(query)) {
    const raw = match[0];
    const lead = raw.search(/[^()[\]{}"“”:!?.*]/);
    if (lead < 0) continue;
    const trail = raw.slice(lead).replace(/[()[\]{}"“”:!?.]+$/, "").length;
    const start = match.index + lead;
    const word = normalize(raw.slice(lead, lead + trail));
    const prefix = /^(mid|pre|post|early|late)-(.+)$/.exec(word);
    const months = /^([a-z]+)-([a-z]+)$/.exec(word);
    const end = start + trail;
    if (prefix) {
      const first = prefix[1] + (prefix[1] === "pre" || prefix[1] === "post" ? "-" : "");
      tokens.push({ word: first, start, end: start + prefix[1].length + 1 }, { word: prefix[2], start: start + prefix[1].length + 1, end });
    } else if (months && MONTHS.has(months[1]) && MONTHS.has(months[2])) {
      const dash = start + months[1].length;
      tokens.push({ word: months[1], start, end: dash }, { word: "-", start: dash, end: dash + 1 }, { word: months[2], start: dash + 1, end });
    } else {
      tokens.push({ word, start, end });
    }
  }
  return tokens;
}

function normalize(word: string): string {
  return word
    .toLowerCase()
    .replace(/’/g, "'")
    .replace(/[–—]/g, "-")
    .replace(/^(?!where|what|who|it|that)([a-z]+)'s$/, "$1");
}

const words = (list: string) => new Set(list.split(" "));

const MONTHS = new Map<string, number>(
  (
    "january jan|february feb|march mar|april apr|may|june jun|july jul|august aug|" +
    "september sep sept|october oct|november nov|december dec"
  )
    .split("|")
    .flatMap((names, number) => names.split(" ").map((name) => [name, number] as [string, number])),
);

const WORD_MONTHS = words("april may june august march");
const PEOPLE_MONTHS = words("april may june august jan");
const SENT_THINGS = words("letter letters email emails mail message messages text texts gift gifts card cards call calls");

const SEASONS = new Map<string, number>([
  ["spring", 2],
  ["summer", 5],
  ["fall", 8],
  ["autumn", 8],
  ["winter", 11],
]);

const NUMBER_WORDS = new Map<string, number>([
  ["a", 1],
  ["an", 1],
  ["one", 1],
  ["two", 2],
  ["three", 3],
  ["four", 4],
  ["five", 5],
  ["six", 6],
  ["seven", 7],
  ["eight", 8],
  ["nine", 9],
  ["ten", 10],
  ["eleven", 11],
  ["twelve", 12],
]);

const DATE_WORDS_BEFORE = words("in from during dated circa around taken shot on of roughly approximately");

const COUNTED = words(
  "people persons men women kids students dollars bucks usd eur euros pounds gbp yen miles km kilometers meters metres feet ft " +
    "words pages lines items rows calories kcal pixels px mg ml kg lbs points steps horsepower hp times units tons gb mb kb rpm volts",
);
const CARS = words("toyota honda ford bmw audi mercedes tesla chevy chevrolet nissan vw volkswagen hyundai kia subaru mazda jeep car truck");
const NAMED_BY_NUMBER = words(
  "iphone ipad windows win office excel word powerpoint outlook ubuntu galaxy pixel surface model version ver v route highway room page pages " +
    "chapter section part area apollo top over under about number no size code id item order fifa nba nfl madden class " +
    "tax taxes budget fiscal fy w2 w-2 form return returns annual report statement invoice",
);

const LEFT_OF_DATE = words(
  "from in of on during within around circa dated taken shot made created modified changed edited saved downloaded uploaded captured recorded filmed written got took " +
    "back way sometime roughly approximately last this earlier later early mid late",
);
const LEFT_OF_TYPE = words("a an the my our this that these those some any every each in as on into");
const RIGHT_OF_TYPE = words("of showing containing featuring called named titled file files");
const OPENERS = [
  "can you find me",
  "can you find",
  "can you show me",
  "can you show",
  "i'm looking for",
  "im looking for",
  "i am looking for",
  "looking for",
  "look for",
  "search for",
  "searching for",
  "where is",
  "where are",
  "where's",
  "wheres",
  "i want",
  "i need",
  "find me",
  "show me",
  "get me",
  "give me",
  "find",
  "show",
  "please",
].map((phrase) => phrase.split(" "));
const LEADING = words("a an the my our some any all every each of with from about showing containing featuring that which and or please file files stuff something anything thing things");
const TRAILING = words("a an the my our of with from in on at and or by to for that which");

const hasContent = (word: string) => /[\p{L}\p{N}]/u.test(word);

interface Range {
  from: Month | null;
  to: Month | null;
}

interface Atom {
  next: number;
  lo: Month;
  hi: Month;
  kind: "year" | "open" | "sure";
  month?: number;
}

const AGE_MONTHS = { day: 0, week: 0, month: 1, year: 12, yr: 12, decade: 120 };

class DateReader {
  readonly thisYear: number;
  readonly thisMonth: Month;

  constructor(
    readonly tokens: Token[],
    readonly now: Date,
  ) {
    this.thisYear = now.getFullYear();
    this.thisMonth = dateToMonth(now);
  }

  word(at: number): string {
    return at >= 0 && at < this.tokens.length ? this.tokens[at].word : "";
  }

  daysBack(days: number): Month {
    return dateToMonth(new Date(this.now.getFullYear(), this.now.getMonth(), this.now.getDate() - days));
  }

  says(at: number, phrase: string): number {
    const parts = phrase.split(" ");
    return parts.every((part, offset) => this.word(at + offset) === part) ? at + parts.length : -1;
  }

  saysAny(at: number, phrases: string[]): number {
    for (const phrase of phrases) {
      const next = this.says(at, phrase);
      if (next >= 0) return next;
    }
    return -1;
  }

  yearAt(at: number, twoDigits = false): number | null {
    const word = this.word(at);
    const whole = /^\d{4}$/.test(word) ? Number(word) : null;
    if (whole !== null) return whole >= 1970 && whole <= this.thisYear ? whole : null;
    const short = /^'(\d{2})$/.exec(word) ?? (twoDigits ? /^(\d{2})$/.exec(word) : null);
    if (!short) return null;
    const year = 2000 + Number(short[1]);
    return year <= this.thisYear ? year : year - 100;
  }

  recentMonth(month: number): Month {
    const here = monthOf(this.thisYear, month);
    return here <= this.thisMonth ? here : here - 12;
  }

  dayAt(at: number): number | null {
    const day = /^(\d{1,2})(st|nd|rd|th)?$/.exec(this.word(at));
    return day && Number(day[1]) >= 1 && Number(day[1]) <= 31 ? Number(day[1]) : null;
  }

  counts(at: number): boolean {
    return COUNTED.has(this.word(at));
  }

  wholeYear(at: number): { next: number; year: number } | null {
    const skipped = this.says(at, "the year");
    const start = skipped >= 0 ? skipped : this.says(at, "year") >= 0 ? at + 1 : at;
    const year = this.yearAt(start);
    if (year !== null) return { next: start + 1, year };
    const last = this.says(at, "last year");
    if (last >= 0) return { next: last, year: this.thisYear - 1 };
    const current = this.says(at, "this year");
    if (current >= 0) return { next: current, year: this.thisYear };
    return null;
  }

  partOfYear(at: number): Atom | null {
    const start = this.says(at, "the") >= 0 ? at + 1 : at;
    const parts: [string, number, number, number?][] = [
      ["early", 0, 3, 0],
      ["mid", 4, 7, 3],
      ["middle of", 4, 7],
      ["late", 8, 11, 7],
      ["beginning of", 0, 2],
      ["start of", 0, 2],
      ["end of", 9, 11],
      ["first half of", 0, 5],
      ["second half of", 6, 11],
      ["q1", 0, 2],
      ["q2", 3, 5],
      ["q3", 6, 8],
      ["q4", 9, 11],
      ["first quarter of", 0, 2],
      ["second quarter of", 3, 5],
      ["third quarter of", 6, 8],
      ["fourth quarter of", 9, 11],
    ];
    for (const [phrase, first, last, intoDecade] of parts) {
      const next = this.says(start, phrase);
      if (next < 0) continue;
      const year = this.wholeYear(next);
      if (year && !this.counts(year.next)) {
        return { next: year.next, lo: monthOf(year.year, first), hi: monthOf(year.year, last), kind: "sure" };
      }
      const decade = intoDecade !== undefined ? this.decadeAt(next) : null;
      if (decade) {
        const lo = decade.lo + intoDecade! * 12;
        return { next: decade.next, lo, hi: lo + 35, kind: "open" };
      }
      if (MONTHS.has(this.word(next))) return this.monthPhrase(next);
    }
    return null;
  }

  decadeAt(at: number): Atom | null {
    const start = this.says(at, "the") >= 0 ? at + 1 : at;
    const word = this.word(start);
    const named = ["eighties", "nineties"].indexOf(word);
    if (named >= 0) return this.decade(start + 1, 1980 + named * 10);
    const match = /^'?(\d{2}|\d{4})'?s$/.exec(word);
    if (!match) return null;
    const number = Number(match[1]);
    if (number % 10 !== 0) return null;
    const year = match[1].length === 4 ? number : number + (number >= 70 ? 1900 : 2000);
    return year >= 1970 && year <= this.thisYear ? this.decade(start + 1, year) : null;
  }

  decade(next: number, year: number): Atom {
    return { next, lo: monthOf(year, 0), hi: monthOf(year + 9, 11), kind: "open" };
  }

  isNamedDay(month: number, day: number): boolean {
    return (month === 6 && day === 4) || (month === 8 && day === 11);
  }

  monthPhrase(at: number): Atom | null {
    const start = this.says(at, "the") >= 0 ? at + 1 : at;
    const day = this.dayAt(start);
    if (day !== null) {
      const name = this.says(start + 1, "of") >= 0 ? start + 2 : start + 1;
      const month = MONTHS.get(this.word(name));
      if (month === undefined) return null;
      const year = this.yearAt(name + 1, true);
      if (year !== null) return { next: name + 2, lo: monthOf(year, month), hi: monthOf(year, month), kind: "sure" };
      if (/^\d{4}$/.test(this.word(name + 1)) || this.isNamedDay(month, day)) return null;
      const recent = this.recentMonth(month);
      return { next: name + 1, lo: recent, hi: recent, kind: "sure", month };
    }
    const before = this.yearAt(start);
    const after = before !== null ? MONTHS.get(this.word(start + 1)) : undefined;
    if (before !== null && after !== undefined) {
      return { next: start + 2, lo: monthOf(before, after), hi: monthOf(before, after), kind: "sure" };
    }

    const month = MONTHS.get(this.word(start));
    if (month === undefined) return null;
    const of = this.says(start + 1, "of") >= 0 ? start + 2 : start + 1;
    const year = this.yearAt(of, of === start + 1 ? false : true);
    if (year !== null && !this.counts(of + 1)) return { next: of + 1, lo: monthOf(year, month), hi: monthOf(year, month), kind: "sure" };
    if (/^\d{4}$/.test(this.word(start + 1))) return null;
    const dayAfter = this.dayAt(start + 1);
    if (dayAfter !== null && !this.counts(start + 2)) {
      const withYear = this.yearAt(start + 2);
      if (withYear !== null) return { next: start + 3, lo: monthOf(withYear, month), hi: monthOf(withYear, month), kind: "sure" };
      if (/^\d{4}$/.test(this.word(start + 2)) || this.isNamedDay(month, dayAfter)) return null;
      const recent = this.recentMonth(month);
      return { next: start + 2, lo: recent, hi: recent, kind: "sure", month };
    }
    const recent = this.recentMonth(month);
    return { next: start + 1, lo: recent, hi: recent, kind: "open", month };
  }

  seasonPhrase(at: number): Atom | null {
    const start = this.says(at, "the") >= 0 ? at + 1 : at;
    const season = SEASONS.get(this.word(start));
    if (season !== undefined) {
      const of = this.says(start + 1, "of") >= 0 ? start + 2 : start + 1;
      const year = this.yearAt(of, true);
      if (year === null || this.counts(of + 1)) return null;
      const lo = season === 11 ? monthOf(year, 0) : monthOf(year, season);
      const hi = season === 11 ? monthOf(year + 1, 1) : monthOf(year, season + 2);
      return { next: of + 1, lo, hi, kind: "sure" };
    }
    return null;
  }

  relative(at: number): Atom | null {
    const sure = (next: number, lo: Month, hi: Month): Atom => ({ next, lo, hi, kind: "sure" });
    const word = this.word(at);
    const after = this.word(at + 1);

    if (word === "today" || word === "todays" || word === "tonight") return sure(at + 1, this.thisMonth, this.thisMonth);
    if (word === "yesterday" || word === "yesterdays") return sure(at + 1, this.daysBack(1), this.daysBack(1));
    if (word === "recently" || word === "lately" || word === "recent") return sure(at + 1, this.thisMonth - 6, this.thisMonth);
    if (word === "most" && after === "recent") return sure(at + 2, this.thisMonth - 6, this.thisMonth);
    if (word === "this" && /^(morning|afternoon|evening)$/.test(after)) return sure(at + 2, this.thisMonth, this.thisMonth);
    if (word === "last" && after === "night") return sure(at + 2, this.daysBack(1), this.daysBack(1));

    if (word === "half" && this.saysAny(at + 1, ["a year ago", "a year back"]) >= 0) return sure(at + 4, this.thisMonth - 6, this.thisMonth - 6);

    if (word === "this" || word === "last" || word === "previous" || word === "past") {
      const past = word !== "this";
      if (after === "week" || after === "weekend") {
        return sure(at + 2, this.daysBack(past ? 14 : 7), this.thisMonth);
      }
      if (after === "month") {
        const month = past ? this.thisMonth - 1 : this.thisMonth;
        return sure(at + 2, month, month);
      }
      if (after === "year" || after === "years") {
        const year = past ? this.thisYear - 1 : this.thisYear;
        return sure(at + 2, monthOf(year, 0), monthOf(year, 11));
      }
      if (after === "quarter") {
        const lo = this.thisMonth - this.thisMonth % 3 - (past ? 3 : 0);
        return sure(at + 2, lo, lo + 2);
      }
      const season = SEASONS.get(after);
      if (season !== undefined) {
        for (let year = this.thisYear; ; year--) {
          const lo = monthOf(year, season);
          const hi = lo + 2;
          if (past ? hi < this.thisMonth : lo <= this.thisMonth) return sure(at + 2, lo, hi);
        }
      }
      const month = MONTHS.get(after);
      if (month !== undefined && word !== "previous") {
        const recent = this.recentMonth(month);
        const lo = past && recent === this.thisMonth ? recent - 12 : recent;
        return sure(at + 2, lo, lo);
      }
    }

    if (word === "the" && this.says(at + 1, "year before last") >= 0) {
      return sure(at + 4, monthOf(this.thisYear - 2, 0), monthOf(this.thisYear - 2, 11));
    }

    return this.ago(at);
  }

  amount(at: number): { next: number; near: number; far: number } | null {
    const word = this.word(at);
    if (/^\d{1,3}$/.test(word)) return { next: at + 1, near: Number(word), far: Number(word) };
    const number = NUMBER_WORDS.get(word);
    if (number !== undefined) {
      if ((word === "a" || word === "an") && this.says(at + 1, "couple") >= 0) return this.amount(at + 1);
      if ((word === "a" || word === "an") && this.says(at + 1, "few") >= 0) return this.amount(at + 1);
      return { next: at + 1, near: number, far: number };
    }
    const fuzzy = word === "couple" ? [1, 3] : word === "few" ? [2, 5] : word === "several" ? [3, 7] : null;
    if (!fuzzy) return null;
    const next = this.says(at + 1, "of") >= 0 ? at + 2 : at + 1;
    return { next, near: fuzzy[0], far: fuzzy[1] };
  }

  back(unit: string, near: number, far: number): { lo: Month; hi: Month } | null {
    const singular = unit.replace(/s$/, "");
    if (singular === "day") return { lo: this.daysBack(far), hi: this.daysBack(near) };
    if (singular === "week") return { lo: this.daysBack((far + 1) * 7), hi: this.daysBack(Math.max(0, near - 1) * 7) };
    if (singular === "month") return { lo: this.thisMonth - far, hi: this.thisMonth - near };
    if (singular === "year" || singular === "yr") return { lo: monthOf(this.thisYear - far, 0), hi: monthOf(this.thisYear - near, 11) };
    if (singular === "decade") return { lo: monthOf(this.thisYear - far * 10, 0), hi: monthOf(this.thisYear - near * 10, 11) };
    return null;
  }

  ago(at: number): Atom | null {
    const start = this.saysAny(at, ["about", "around", "roughly", "almost", "nearly"]);
    const amount = this.amount(start >= 0 ? start : at);
    if (!amount) return null;
    const back = this.back(this.word(amount.next), amount.near, amount.far);
    if (!back || !/^(ago|back)$/.test(this.word(amount.next + 1))) return null;
    return { next: amount.next + 2, lo: back.lo, hi: back.hi, kind: "sure" };
  }

  digits(at: number): Atom | null {
    const word = this.word(at);
    const known = (year: number) => year >= 1970 && year <= this.thisYear;
    const sure = (lo: Month, hi: Month): Atom => ({ next: at + 1, lo: Math.min(lo, hi), hi: Math.max(lo, hi), kind: "sure" });
    const inRange = (month: number) => month >= 1 && month <= 12;

    let match = /^(\d{4})[-/.](\d{1,2})[-/.](\d{1,2})$/.exec(word);
    if (match) {
      if (!known(Number(match[1])) || !inRange(Number(match[2]))) return null;
      return sure(monthOf(Number(match[1]), Number(match[2]) - 1), monthOf(Number(match[1]), Number(match[2]) - 1));
    }
    match = /^(\d{1,2})[-/.](\d{1,2})[-/.](\d{4}|\d{2})$/.exec(word);
    if (match) {
      const year = match[3].length === 4 ? Number(match[3]) : 2000 + Number(match[3]);
      if (!known(year)) return null;
      const [a, b] = [Number(match[1]), Number(match[2])];
      if (a > 12 && b > 12) return null;
      if (a > 12) return sure(monthOf(year, b - 1), monthOf(year, b - 1));
      if (b > 12) return sure(monthOf(year, a - 1), monthOf(year, a - 1));
      if (a === 0 || b === 0) return null;
      return sure(monthOf(year, a - 1), monthOf(year, b - 1));
    }
    match = /^(\d{4})[-/.](\d{2})$/.exec(word);
    if (match) {
      const [year, second] = [Number(match[1]), Number(match[2])];
      if (!known(year)) return null;
      if (inRange(second)) return sure(monthOf(year, second - 1), monthOf(year, second - 1));
      const end = Math.floor(year / 100) * 100 + second;
      return end > year && known(end) ? sure(monthOf(year, 0), monthOf(end, 11)) : null;
    }
    match = /^(\d{4})-(\d{4})$/.exec(word);
    if (match) {
      if (!known(Number(match[1])) || !known(Number(match[2]))) return null;
      return sure(monthOf(Number(match[1]), 0), monthOf(Number(match[2]), 11));
    }
    match = /^(\d{1,2})\/(\d{4})$/.exec(word) ?? /^(\d{2})-(\d{4})$/.exec(word);
    if (match) {
      if (!inRange(Number(match[1])) || !known(Number(match[2]))) return null;
      return sure(monthOf(Number(match[2]), Number(match[1]) - 1), monthOf(Number(match[2]), Number(match[1]) - 1));
    }
    return null;
  }

  atom(at: number): Atom | null {
    const digits = this.digits(at);
    if (digits) return digits;
    const part = this.partOfYear(at);
    if (part) return part;
    const season = this.seasonPhrase(at);
    if (season) return season;
    const relative = this.relative(at);
    if (relative) return relative;
    const month = this.monthPhrase(at);
    if (month) return month;
    const decade = this.decadeAt(at);
    if (decade) return decade;
    const year = this.wholeYear(at);
    if (year) {
      if (this.counts(year.next)) return null;
      return { next: year.next, lo: monthOf(year.year, 0), hi: monthOf(year.year, 11), kind: "year" };
    }
    return null;
  }

  bareYearIsDate(at: number, atom: Atom): boolean {
    const before = at > 0 ? this.word(at - 1) : "";
    if (NAMED_BY_NUMBER.has(before)) return false;
    if (before === "of" && this.word(at - 2) === "class") return false;
    const after = this.word(atom.next);
    return after !== "by" && !CARS.has(after) && !CARS.has(before);
  }

  joined(first: Atom, last: Atom): { lo: Month; hi: Month } {
    if (first.month !== undefined) {
      const hi = last.month !== undefined ? last.lo : last.hi;
      const lo = monthOf(Math.floor(hi / 12), first.month);
      return { lo: lo > hi ? lo - 12 : lo, hi };
    }
    if (last.month !== undefined) {
      const hi = monthOf(Math.floor(first.hi / 12), last.month);
      return { lo: first.lo, hi: hi < first.lo ? hi + 12 : hi };
    }
    return { lo: Math.min(first.lo, last.lo), hi: Math.max(first.hi, last.hi) };
  }

  after(at: number): { next: number; open: "from" | "to" } | null {
    const later = this.saysAny(at, ["or later", "or after", "or newer", "and later", "and after", "and newer", "and up", "onwards", "onward"]);
    if (later >= 0) return { next: later, open: "to" };
    const earlier = this.saysAny(at, ["or earlier", "or before", "or older", "and earlier", "and before", "and older"]);
    if (earlier >= 0) return { next: earlier, open: "from" };
    return null;
  }

  read(at: number): (Span & Range) | null {
    return this.between(at) ?? this.comparison(at) ?? this.window(at) ?? this.around(at) ?? this.afterWord(at) ?? this.onItsOwn(at);
  }

  between(at: number): (Span & Range) | null {
    const word = this.word(at);
    const led = word === "between" || (DATE_WORDS_BEFORE.has(word) && word !== "of" && word !== "on");
    const start = led ? at + 1 : at;
    const first = this.atom(start);
    if (!first) return null;
    const links = word === "between" ? ["and", "&", "to", "-"] : ["to", "until", "till", "through", "thru", "-"];
    const link = this.saysAny(first.next, links);
    if (link < 0) return null;
    const last = this.atom(link);
    if (!last) return null;
    if (!led && first.kind === "open" && last.kind === "open") return null;
    if (!led && first.kind === "year" && !this.bareYearIsDate(at, first)) return null;
    const { lo, hi } = this.joined(first, last);
    return { start: at, end: last.next, from: lo, to: hi };
  }

  comparison(at: number): (Span & Range) | null {
    const compare = (phrases: string[], make: (atom: Atom) => Range): (Span & Range) | null => {
      const next = this.saysAny(at, phrases);
      if (next < 0) return null;
      const date = this.atom(next);
      return date ? { start: at, end: date.next, ...make(date) } : null;
    };
    const before = (date: Atom): Range => ({ from: null, to: date.lo - 1 });
    const upTo = (date: Atom): Range => ({ from: null, to: date.hi });
    const later = (date: Atom): Range => ({ from: date.hi + 1, to: null });
    const since = (date: Atom): Range => ({ from: date.lo, to: null });

    if (this.word(at) === "after" && this.word(at - 1) === "and" && this.word(at - 2) === "before") return null;
    const age = this.age(at);
    return (
      age ??
      compare(["before", "pre-", "prior to", "earlier than", "older than"], before) ??
      compare(["until", "till", "through", "thru", "up to", "no later than", "not after"], upTo) ??
      compare(["after", "post-", "later than", "newer than", "more recent than"], later) ??
      compare(["since", "starting from", "starting in", "starting", "beginning in", "no earlier than", "not before"], since)
    );
  }

  age(at: number): (Span & Range) | null {
    for (const [phrase, older] of [
      ["older than", true],
      ["more than", true],
      ["over", true],
      ["newer than", false],
      ["less than", false],
      ["under", false],
    ] as [string, boolean][]) {
      const next = this.says(at, phrase);
      if (next < 0) continue;
      const amount = this.amount(next);
      if (!amount) continue;
      const unit = this.word(amount.next);
      const singular = unit.replace(/s$/, "");
      const months = (AGE_MONTHS as Record<string, number | undefined>)[singular];
      if (months === undefined) continue;
      const tail = this.word(amount.next + 1);
      const ended = tail === "ago" || tail === "old" || tail === "back";
      if (!ended && !phrase.endsWith("than")) continue;
      if (!ended && phrase === "more than") continue;
      if (!ended && phrase === "less than") continue;
      const end = amount.next + (ended ? 2 : 1);
      const edge = months === 0 ? this.daysBack(amount.far * (singular === "week" ? 7 : 1)) : this.thisMonth - amount.far * months;
      return older ? { start: at, end, from: null, to: edge } : { start: at, end, from: edge, to: null };
    }
    return null;
  }

  window(at: number): (Span & Range) | null {
    let start = at;
    if (this.saysAny(start, ["within", "in", "over", "from", "during"]) >= 0) start++;
    if (this.says(start, "the") >= 0) start++;
    if (this.saysAny(start, ["last", "past"]) < 0) return null;
    const after = this.word(start + 1);
    const amount = this.amount(start + 1);
    if (amount) {
      const unit = this.word(amount.next);
      const lo = this.windowStart(unit, amount.far);
      return lo !== null ? { start: at, end: amount.next + 1, from: lo, to: this.thisMonth } : null;
    }
    if (this.word(start) === "past") {
      const lo = this.windowStart(after, 1);
      if (lo !== null) return { start: at, end: start + 2, from: lo, to: this.thisMonth };
    }
    return null;
  }

  windowStart(unit: string, number: number): Month | null {
    const singular = unit.replace(/s$/, "");
    if (singular === "day") return this.daysBack(number);
    if (singular === "week") return this.daysBack(number * 7);
    if (singular === "month") return this.thisMonth - number;
    if (singular === "year" || singular === "yr") return this.thisMonth - number * 12;
    return null;
  }

  around(at: number): (Span & Range) | null {
    const next = this.saysAny(at, ["sometime around", "around", "circa", "roughly", "approximately"]);
    if (next < 0) return null;
    const date = this.atom(next);
    if (!date || date.kind === "open") return null;
    const by = date.kind === "year" ? 12 : 1;
    return { start: at, end: date.next, from: date.lo - by, to: date.hi + by };
  }

  afterWord(at: number): (Span & Range) | null {
    const led = DATE_WORDS_BEFORE.has(this.word(at));
    const opened = led ? at + 1 : at;
    const date = this.atom(opened);
    if (!date) return null;
    const after = this.after(date.next);
    if (this.word(at) === "of" && (date.kind === "open" || this.word(at - 1) === "class")) return null;
    const on = this.word(at) === "from" && this.says(date.next, "on") >= 0 ? date.next + 1 : -1;
    if (after === null && on < 0) return null;
    if (!led && date.kind === "open") return null;
    if (!led && date.kind === "year" && !this.bareYearIsDate(at, date)) return null;
    if (on >= 0) return { start: at, end: on, from: date.lo, to: null };
    return after!.open === "to"
      ? { start: at, end: after!.next, from: date.lo, to: null }
      : { start: at, end: after!.next, from: null, to: date.hi };
  }

  onItsOwn(at: number): (Span & Range) | null {
    const word = this.word(at);
    const led = DATE_WORDS_BEFORE.has(word);
    const start = led ? at + 1 : at;
    const date = this.atom(start);
    if (!date) return null;
    if (led) {
      const isMonth = date.month !== undefined || MONTHS.has(this.word(start));
      if (word === "of") {
        if (date.kind === "open" || isMonth || this.word(at - 1) === "class") return null;
      }
      if (word === "on" && date.kind !== "sure") return null;
      if (word === "from" && date.kind === "open" && PEOPLE_MONTHS.has(this.word(start)) && SENT_THINGS.has(this.word(at - 1))) return null;
      return this.withOthers(at, date);
    }
    if (date.kind === "open") return null;
    if (date.kind === "year" && (!this.bareYearIsDate(at, date) || /^(19\d\d|2000)$/.test(this.word(at)))) return null;
    return this.withOthers(at, date);
  }

  withOthers(at: number, date: Atom): Span & Range {
    let { lo, hi, next } = date;
    if (date.kind === "open" && hi - lo === 119) {
      for (;;) {
        const link = this.saysAny(next, ["and", "or", "&"]);
        const decade = link >= 0 ? this.decadeAt(link) : this.decadeAt(next);
        if (!decade) break;
        lo = Math.min(lo, decade.lo);
        hi = Math.max(hi, decade.hi);
        next = decade.next;
      }
    }
    if (date.kind === "year") {
      for (;;) {
        const link = this.saysAny(next, ["and", "or", "&"]);
        const year = link >= 0 ? this.yearAt(link) : this.yearAt(next);
        if (year === null || this.counts((link >= 0 ? link : next) + 1)) break;
        const here = link >= 0 ? link : next;
        lo = Math.min(lo, monthOf(year, 0));
        hi = Math.max(hi, monthOf(year, 11));
        next = here + 1;
      }
    }
    return { start: at, end: next, from: lo, to: hi };
  }
}

function readDates(tokens: Token[], now: Date, ignored: Set<string>, wordsOf: (span: Span) => string): { range: Range; spans: Span[] } {
  const reader = new DateReader(tokens, now);
  const range: Range = { from: null, to: null };
  const spans: Span[] = [];
  for (let at = 0; at < tokens.length; ) {
    const found = reader.read(at);
    if (!found) {
      at++;
      continue;
    }
    at = found.end;
    if (ignored.has(wordsOf(found))) continue;
    if (spans.length === 0) {
      range.from = found.from;
      range.to = found.to;
      spans.push(found);
      continue;
    }
    const haveBoth = range.from !== null && range.to !== null;
    const bothSides = found.from !== null && found.to !== null;
    if (haveBoth && bothSides) {
      range.from = Math.min(range.from!, found.from!);
      range.to = Math.max(range.to!, found.to!);
      spans.push(found);
    } else if (range.to === null && found.from === null && found.to! >= range.from!) {
      range.to = found.to;
      spans.push(found);
    } else if (range.from === null && found.to === null && found.from! <= range.to!) {
      range.from = found.from;
      spans.push(found);
    }
  }
  return { range, spans };
}

interface TypeWord {
  fileType: Category;
  keep: boolean;
}

function typeWords(fileType: Category, generic: string, descriptive = ""): [string, TypeWord][] {
  return [
    ...generic.split(" ").filter(Boolean).map((word): [string, TypeWord] => [word, { fileType, keep: false }]),
    ...descriptive.split(" ").filter(Boolean).map((word): [string, TypeWord] => [word, { fileType, keep: true }]),
  ];
}

const TYPE_WORDS = new Map<string, TypeWord>([
  ...typeWords("image", "photo photos photograph photographs pic pics picture pictures image images img imgs jpg jpgs jpeg jpegs jfif png pngs webp bmp tif tiff heic heif avif dng cr2 cr3 nef arw", "screenshot screenshots screencap screencaps selfie selfies meme memes wallpaper wallpapers gif gifs"),
  ...typeWords("video", "video videos vid vids mp4 mp4s m4v mov mkv avi webm 3gp mpg mpeg mts m2ts wmv", "movie movies footage vlog vlogs"),
  ...typeWords("audio", "audio mp3 mp3s wav flac m4a m4b aac aiff ogg amr wma", "song songs music podcast podcasts audiobook audiobooks"),
  ...typeWords("document", "document documents doc docs docx pdf pdfs txt rtf xlsx pptx odt ods odp epub epubs", "resume resumes résumé résumés cv essay essays thesis dissertation ebook ebooks e-book e-books manuscript manuscripts spreadsheet spreadsheets"),
  ...typeWords("code", "code sourcecode codebase", "script scripts function functions"),
]);

const TYPE_PHRASES: [string, TypeWord][] = [
  ["screen recording", { fileType: "video", keep: true }],
  ["screen recordings", { fileType: "video", keep: true }],
  ["voice memo", { fileType: "audio", keep: true }],
  ["voice memos", { fileType: "audio", keep: true }],
  ["voice note", { fileType: "audio", keep: true }],
  ["voice notes", { fileType: "audio", keep: true }],
  ["voice message", { fileType: "audio", keep: true }],
  ["voice messages", { fileType: "audio", keep: true }],
  ["voice recording", { fileType: "audio", keep: true }],
  ["voice recordings", { fileType: "audio", keep: true }],
  ["sound file", { fileType: "audio", keep: false }],
  ["sound files", { fileType: "audio", keep: false }],
  ["sound clip", { fileType: "audio", keep: false }],
  ["sound clips", { fileType: "audio", keep: false }],
  ["audio book", { fileType: "audio", keep: true }],
  ["audio books", { fileType: "audio", keep: true }],
  ["video clip", { fileType: "video", keep: false }],
  ["video clips", { fileType: "video", keep: false }],
  ["music video", { fileType: "video", keep: true }],
  ["music videos", { fileType: "video", keep: true }],
  ["text file", { fileType: "document", keep: false }],
  ["text files", { fileType: "document", keep: false }],
  ["word doc", { fileType: "document", keep: false }],
  ["word docs", { fileType: "document", keep: false }],
  ["word document", { fileType: "document", keep: false }],
  ["word documents", { fileType: "document", keep: false }],
  ["word file", { fileType: "document", keep: false }],
  ["word files", { fileType: "document", keep: false }],
  ["cover letter", { fileType: "document", keep: true }],
  ["cover letters", { fileType: "document", keep: true }],
  ["source code", { fileType: "code", keep: false }],
  ["code file", { fileType: "code", keep: false }],
  ["code files", { fileType: "code", keep: false }],
];

const NOT_A_TYPE = new Set(
  (
    "video game|video games|videogame|video call|video calls|video card|video cards|video camera|video cameras|video editor|video player|video store|" +
    "picture frame|picture frames|picture book|picture books|big picture|motion picture|" +
    "image processing|image editor|disk image|disk images|docker image|docker images|iso image|system image|" +
    "photo album|photo albums|photo booth|photo frame|photo frames|photo id|photo editor|photo printer|photo paper|photo shoot|" +
    "audio cable|audio cables|audio interface|audio jack|audio system|audio equipment|audio settings|audio driver|audio drivers|" +
    "music festival|music festivals|music teacher|music lesson|music lessons|music school|music store|music room|music stand|music theory|music class|sheet music|music sheet|" +
    "song lyrics|song list|" +
    "movie poster|movie posters|movie ticket|movie tickets|movie night|movie theater|movie theatre|movie review|movie reviews|movie script|movie list|movie still|movie stills|movie quote|movie quotes|" +
    "document camera|document scanner|documents folder|document folder|pdf editor|pdf reader|pdf viewer|cv joint|doc martens|" +
    "qr code|qr codes|zip code|zip codes|postal code|postal codes|area code|area codes|dress code|promo code|promo codes|discount code|" +
    "discount codes|coupon code|coupon codes|bar code|bar codes|morse code|code of conduct|film script|tv script|play script|wedding function"
  ).split("|"),
);
const NOT = words("no not without non never");
const HEAD_OF = words("of showing containing featuring");

interface TypeCandidate extends Span, TypeWord {}

function typeCandidates(tokens: Token[], taken: boolean[], ignored: Set<string>, wordsOf: (span: Span) => string): TypeCandidate[] {
  const found: TypeCandidate[] = [];
  const free = (at: number) => at < tokens.length && !taken[at];
  for (let at = 0; at < tokens.length; at++) {
    if (!free(at)) continue;
    const word = tokens[at].word;
    const two = free(at + 1) ? `${word} ${tokens[at + 1].word}` : "";
    if (two && NOT_A_TYPE.has(two)) {
      at++;
      continue;
    }
    const before = at > 0 ? tokens[at - 1].word : "";
    const phrase = two ? TYPE_PHRASES.find(([name]) => name === two) : undefined;
    let candidate: TypeCandidate | null = null;
    if (phrase) {
      candidate = { start: at, end: at + 2, ...phrase[1] };
    } else {
      const extension = /.\.([a-z0-9]+)$/.exec(word);
      const known = extension ? TYPE_WORDS.get(extension[1]) : undefined;
      if (known) candidate = { start: at, end: at + 1, fileType: known.fileType, keep: true };
      else {
        const single = TYPE_WORDS.get(word);
        if (single) candidate = { start: at, end: at + 1, ...single };
      }
    }
    if (!candidate) continue;
    at = candidate.end - 1;
    if (NOT.has(before)) continue;
    if (ignored.has(wordsOf(candidate))) continue;
    found.push(candidate);
  }
  return found;
}

function chooseType(candidates: TypeCandidate[], tokens: Token[]): TypeCandidate | null {
  if (candidates.length === 0) return null;
  const types = new Set(candidates.map((candidate) => candidate.fileType));
  if (types.size === 1) return candidates[0];
  for (let at = 0; at + 1 < candidates.length; at++) {
    const [one, other] = [candidates[at], candidates[at + 1]];
    const between = tokens.slice(one.end, other.start).map((token) => token.word);
    if (one.fileType !== other.fileType && between.length === 1 && /^(and|or|&|\/|plus)$/.test(between[0])) return null;
  }
  for (const candidate of candidates) {
    if (candidate.end < tokens.length && HEAD_OF.has(tokens[candidate.end].word)) return candidate;
  }
  return candidates.find((candidate) => !candidate.keep) ?? candidates[0];
}

function trimEnds(tokens: Token[], taken: boolean[], somethingTaken: boolean) {
  const kept = tokens.map((_, at) => at).filter((at) => !taken[at]);
  let asked = false;
  for (;;) {
    const opener = OPENERS.find((phrase) => phrase.every((part, offset) => offset < kept.length && tokens[kept[offset]].word === part));
    if (!opener) break;
    kept.splice(0, opener.length).forEach((at) => (taken[at] = true));
    asked = true;
  }

  const leading = somethingTaken ? LEADING : asked ? words("a an the my our some any all") : words("my our");
  while (kept.length > (somethingTaken || asked ? 0 : 1)) {
    const word = tokens[kept[0]].word;
    if (hasContent(word) && !leading.has(word)) break;
    taken[kept.shift()!] = true;
  }
  if (taken[tokens.length - 1]) {
    while (kept.length > 0) {
      const word = tokens[kept[kept.length - 1]].word;
      if (hasContent(word) && !TRAILING.has(word)) break;
      taken[kept.pop()!] = true;
    }
  }
}

function leftOver(query: string, tokens: Token[], taken: boolean[]): string {
  let text = "";
  let previous = -1;
  tokens.forEach((token, at) => {
    if (taken[at]) return;
    if (previous >= 0) text += previous === at - 1 ? query.slice(tokens[previous].end, token.start) : " ";
    text += query.slice(token.start, token.end);
    previous = at;
  });
  return text;
}

export function understand(query: string, now: Date, ignored: readonly string[] = [], asFileTime: readonly string[] = []): Understood {
  if (query.trim() === "") return NOTHING;
  // Protect literal spans, not the entire query: outside type/date filters still apply.
  // Placeholders only exist during parsing; every user-visible/search string is restored.
  const literals: string[] = [];
  let prefix = "sgliteral";
  while (query.includes(prefix)) prefix += "x";
  const masked = query.replace(/「[^」]*」|『[^』]*』|"[^"]*"|“[^”]*”|(?:[A-Za-z]:[\\/]|\\\\)[^\s]+|[^\s「」『』"“”]+\.[a-z\d]{1,8}(?=$|\s)/gi, value => {
    const token = `${prefix}${literals.length}token`;
    literals.push(value);
    return token;
  });
  if (literals.length) {
    const restore = (value: string) => literals.reduce((s, literal, i) => s.split(`${prefix}${i}token`).join(literal), value);
    const result = understand(masked, now, ignored, asFileTime);
    // A filename extension can identify type in a mixed query, without parsing words inside the name.
    const outside = masked.replace(new RegExp(`${prefix}\\d+token`, "g"), "").trim();
    if ((outside || !/[ぁ-ヿ]|写真|画像|動画|音声|文書/.test(query)) && !result.fileType) {
      const types = literals.filter(s => !/^[「『"“]/.test(s)).map(s => ({ name: s, kind: TYPE_WORDS.get(/\.([a-z\d]+)$/i.exec(s)?.[1].toLowerCase() ?? "") }));
      const known = types.filter(s => s.kind && !ignored.includes(s.name.toLowerCase()));
      if (known.length && new Set(known.map(s => s.kind!.fileType)).size === 1) {
        result.fileType = known[0].kind!.fileType;
        result.fileTypeWords = [known[0].name.toLowerCase()];
      }
    }
    return { ...result, text: restore(result.text), fileTypeWords: result.fileTypeWords.map(restore) };
  }
  const japanese = readJapanese(query, now, ignored, asFileTime);
  if (japanese) return japanese;
  // SeekGrain: Chinese has no spaces between words, so it is read first, on the whole string; what is left
  // (often Latin words, such as "PDF" or "Python") then goes through Mesa's reader.
  if (HAS_CJK.test(query)) {
    const zh = readChinese(query, now, new Set(ignored), new Set(asFileTime));
    const aboutDates = zh.about.words.length > 0 ? { words: zh.about.words, from: zh.about.from !== null ? period(zh.about.from) : null, to: zh.about.to !== null ? period(zh.about.to) : null } : null;
    const latinIgnored = aboutDates ? [...ignored, ...aboutDates.words.flatMap((word) => word.match(/\d{4}/g) ?? [])] : ignored;
    if (zh.found) {
      const rest = zh.rest.trim();
      const latin = rest !== "" ? understandLatin(rest, now, latinIgnored) : { ...NOTHING };
      const text = chineseText(latin.text);
      const fileType = zh.language ? "code" : (zh.fileType ?? latin.fileType);
      return {
        fileType,
        from: zh.from !== null || zh.to !== null ? (zh.from !== null ? period(zh.from) : null) : latin.from,
        to: zh.from !== null || zh.to !== null ? (zh.to !== null ? period(zh.to) : null) : latin.to,
        text: text === "" && fileType === null && zh.from === null && zh.to === null ? cleanQuery(query) : text,
        fileTypeWords: [...zh.typeWords, ...latin.fileTypeWords],
        dateWords: [...zh.dateWords, ...latin.dateWords],
        language: zh.language ?? latin.language,
        project: latin.project,
        tests: latin.tests,
        aboutDates,
      };
    }
    if (aboutDates) return { ...understandLatin(query, now, latinIgnored), aboutDates };
  }
  return understandLatin(query, now, ignored);
}


function readJapanese(query: string, now: Date, ignored: readonly string[], asFileTime: readonly string[]): Understood | null {
  if (!/[ぁ-ヿ]|写真|画像|動画|音声|文書/.test(query) || /照片|相片|图片|圖片|视频|視頻|影片|音频|音訊|錄音|文档|文件|上[个個]月|本月|去年.*的/.test(query)) return null;
  const kinds: Record<string, Category> = {
    写真: "image", 画像: "image", スクリーンショット: "image",
    動画: "video", ビデオ: "video", 音声: "audio", 録音ファイル: "audio",
    文書: "document", ドキュメント: "document", PDF: "document", ソースコード: "code",
  };
  const type = /(写真|画像|スクリーンショット|動画|ビデオ|音声|録音ファイル|文書|ドキュメント|PDF|ソースコード)(?:ファイル)?(?:を(?:探して|探す|検索して|検索)(?:ください)?)?[。！!]?$/i.exec(query.trim());
  const beforeType = type ? query.trim().slice(0, type.index) : "";
  const boundary = beforeType === "" || /(?:の|\s|(?:撮影|作成|保存|更新|録音|ダウンロード)(?:した|された))$/.test(beforeType);
  const word = boundary ? type?.[1] : undefined;
  const fileType = word && !ignored.includes(word.toLowerCase()) ? kinds[word.toUpperCase() === "PDF" ? "PDF" : word] : null;
  // Kana signals a Japanese phrase: don't let shared Han characters be interpreted as Chinese dates.
  if (!fileType && !/[ぁ-ヿ]/.test(query)) return null;
  let rest = fileType && type ? beforeType.replace(/の$/, "").trim() : query;
  // A screenshot is both a file kind and content, matching the existing zh/en convention.
  const keepType = !!fileType && word === "スクリーンショット";
  let from: Period | null = null, to: Period | null = null;
  const dateWords: string[] = [];
  let aboutDates: Understood["aboutDates"] = null;
  const date = /^(今月|先月|先々月|今年|去年|昨年|一昨年|\d{4}年(?:\d{1,2}月)?)(?=の|に|\s|$)/.exec(rest);
  if (date && !ignored.includes(date[1])) {
    const value = date[1];
    const current = dateToMonth(now);
    const relativeMonth = ["今月", "先月", "先々月"].indexOf(value);
    const relativeYear = ["今年", "去年", "昨年", "一昨年"].indexOf(value);
    const absolute = /^(\d{4})年(?:(\d{1,2})月)?$/.exec(value);
    let lo: Month | null = null, hi: Month | null = null;
    if (relativeMonth >= 0) lo = hi = current - relativeMonth;
    else if (relativeYear >= 0) {
      lo = monthOf(now.getFullYear() - [0, 1, 1, 2][relativeYear], 0); hi = lo + 11;
    } else if (absolute) {
      const year = Number(absolute[1]), month = Number(absolute[2] ?? 1);
      if (year >= 1970 && year <= now.getFullYear() && month >= 1 && month <= 12) {
        lo = monthOf(year, month - 1); hi = absolute[2] ? lo : lo + 11;
      }
    }
    const tail = rest.slice(value.length);
    const action = /^に(?:撮影|作成|保存|更新|録音|ダウンロード)(?:した|された)/.exec(tail);
    // Only a bare period beside a file noun is unambiguous enough without a verb.
    const fileDate = !!action || (!!fileType && tail.trim() === "") || asFileTime.includes(value);
    if (lo !== null && hi !== null) {
      if (fileDate) {
        from = period(lo); to = period(hi); dateWords.push(value);
        rest = tail.slice(action?.[0].length ?? 0).replace(/^の/, "").trim();
      } else aboutDates = { words: [value], from: period(lo), to: period(hi) };
    }
  }
  // Keep the original description intact; the Latin reader still handles explicit mixed-language filters.
  const latin = understandLatin(rest, now, [...ignored, ...(aboutDates ? aboutDates.words : [])]);
  return { ...latin, fileType: fileType ?? latin.fileType, text: keepType ? `${latin.text} ${word}`.trim() : latin.text,
    fileTypeWords: [...(fileType && word ? [word.toLowerCase()] : []), ...latin.fileTypeWords],
    from: from ?? latin.from, to: to ?? latin.to, dateWords: [...dateWords, ...latin.dateWords], aboutDates };
}

function understandLatin(query: string, now: Date, ignored: readonly string[]): Understood {
  const tokens = tokenize(query);
  if (tokens.length === 0) return { ...NOTHING, text: cleanQuery(query) };
  const taken = tokens.map(() => false);
  const ignoredSet = new Set(ignored);
  const wordsOf = (span: Span) => query.slice(tokens[span.start].start, tokens[span.end - 1].end).toLowerCase();

  const dates = readDates(tokens, now, ignoredSet, wordsOf);
  for (const span of dates.spans) {
    for (let at = span.start; at < span.end; at++) taken[at] = true;
    let left = span.start - 1;
    for (; left >= 0 && !taken[left] && LEFT_OF_DATE.has(tokens[left].word); left--) taken[left] = true;
    if (left < span.start - 1 && left >= 0 && /^(i|we)$/.test(tokens[left].word)) {
      taken[left] = true;
      if (left > 0 && /^(that|which)$/.test(tokens[left - 1].word)) taken[left - 1] = true;
    }
  }

  const code = readCode(query, ignoredSet);
  for (const [from, to] of code.spans) {
    tokens.forEach((token, at) => {
      if (token.start < to && token.end > from) taken[at] = true;
    });
  }
  const saysCode = code.language !== null || code.project !== null || code.tests !== null;

  const allCandidates = typeCandidates(tokens, taken, ignoredSet, wordsOf);
  const candidates = saysCode ? allCandidates.filter((candidate) => candidate.fileType === "code") : allCandidates;
  const type = chooseType(candidates, tokens);
  for (const same of type ? candidates.filter((candidate) => candidate.fileType === type.fileType && !candidate.keep) : []) {
    for (let at = same.start; at < same.end; at++) taken[at] = true;
    for (let at = same.start - 1; at >= 0 && !taken[at] && LEFT_OF_TYPE.has(tokens[at].word); at--) taken[at] = true;
  }
  if (type) {
    let at = type.end;
    const said = /^(i|we)$/.test(tokens[at]?.word ?? "") || (/^(that|which)$/.test(tokens[at]?.word ?? "") && /^(i|we)$/.test(tokens[at + 1]?.word ?? ""));
    if (said && !type.keep) {
      at += /^(i|we)$/.test(tokens[at].word) ? 1 : 2;
      if (/^(took|take|shot|made|recorded|filmed|wrote|saved|downloaded|have|had|got)$/.test(tokens[at]?.word ?? "")) {
        for (let drop = type.end; drop <= at; drop++) taken[drop] = true;
        at++;
      } else at = type.end;
    }
    if (!type.keep && at < tokens.length && !taken[at] && RIGHT_OF_TYPE.has(tokens[at].word)) taken[at] = true;
    else if (type.keep && at < tokens.length && !taken[at] && /^(file|files)$/.test(tokens[at].word)) taken[at] = true;
  }

  const range = dates.range;
  const dateSpans = [...dates.spans];
  if (type && dates.spans.length === 0) {
    for (const at of [type.start - 1, type.end]) {
      if (at < 0 || at >= tokens.length || taken[at]) continue;
      const month = /^[a-z]+$/.test(tokens[at].word) && tokens[at].word.length > 3 ? MONTHS.get(tokens[at].word) : undefined;
      if (month === undefined || WORD_MONTHS.has(tokens[at].word) || ignoredSet.has(tokens[at].word)) continue;
      const recent = new DateReader(tokens, now).recentMonth(month);
      range.from = recent;
      range.to = recent;
      taken[at] = true;
      dateSpans.push({ start: at, end: at + 1 });
      break;
    }
  }

  const removed = taken.some(Boolean);
  trimEnds(tokens, taken, removed);
  let text = leftOver(query, tokens, taken);
  if (text === "" && !type && range.from === null && range.to === null) text = query;
  if (!taken.some(Boolean)) text = query;

  return {
    fileType: saysCode ? "code" : type ? type.fileType : null,
    from: range.from !== null ? period(range.from) : null,
    to: range.to !== null ? period(range.to) : null,
    text: cleanQuery(text),
    fileTypeWords: type ? [wordsOf(type)] : [],
    dateWords: dateSpans.map(wordsOf),
    language: code.language,
    project: code.project,
    tests: code.tests,
    aboutDates: null,
  };
}


const HAS_CJK = /[\u3400-\u9fff]/;

interface ChineseReading {
  found: boolean;
  fileType: Category | null;
  typeWords: string[];
  from: Month | null;
  to: Month | null;
  dateWords: string[];
  language: string | null;
  rest: string;
  about: { words: string[]; from: Month | null; to: Month | null };
}

const ZH_TYPES: [RegExp, Category, boolean][] = [
  // [words, type, keep the words in the text (they also say what is in the file)]
  [/照片|相片|图片|圖片|图像|圖像|图画|圖畫|相册里的图|相冊裡的圖/, "image", false],
  [/截图|截圖|截屏|螢幕截圖|屏幕截图|屏幕截圖|自拍|壁纸|桌布|表情包|证件照|證件照|合影/, "image", true],
  [/视频|視頻|影片|录像|錄像|錄影|短片|视频文件/, "video", false],
  [/电影|電影|录屏|錄屏|螢幕錄影|屏幕录制|屏幕錄製|监控录像|監控錄像/, "video", true],
  [/音频|音頻|音訊|录音|錄音|音频文件|声音文件|聲音檔案/, "audio", false],
  [/语音|語音|音乐|音樂|歌曲|播客|有声书|有聲書|会议录音|會議錄音/, "audio", true],
  [/文档|文件|文本文件|文字文件|文字檔案|电子文档|電子文件/, "document", false],
  [/表格|电子表格|試算表|简历|履歷|论文|論文|电子书|電子書|幻灯片|投影片|演示文稿|簡報|合同|合約|发票|發票|报告|報告|说明书|說明書|讲义|講義/, "document", true],
  [/源代码|源码|代码|原始碼|程式碼/, "code", false],
  [/脚本|腳本|程序|程式/, "code", true],
];
const ZH_NOT_A_TYPE = /(?:影片|視頻)(?:通話|會議|剪輯軟體|剪輯軟件|播放器)|圖片(?:編輯器|檢視器)|相片(?:編輯器|列印機)|音訊(?:介面|設備|裝置|輸入|輸出|設定|處理|驅動程式)|程式碼(?:規範|審查流程)|视频(通话|会议|号|卡|剪辑软件|播放器)|图片(编辑器|查看器)|照片(墙|打印机|编辑器)|音频(线|接口|驱动|设备)|代码(规范|审查流程)|(?:错误|故障)代码(?=\s*[:：#]?\s*[A-Za-z0-9_-]*\d)/g;
const ZH_NOT = /(不是|不要|除了|没有|沒有|非)$/;

const ZH_DIGITS: Record<string, number> = { 零: 0, 〇: 0, 一: 1, 二: 2, 两: 2, 兩: 2, 三: 3, 四: 4, 五: 5, 六: 6, 七: 7, 八: 8, 九: 9 };
const ZH_QUARTER = "第?\\s*([一二三四1-4])\\s*季(?:度)?";
const ZH_NUMBER = "\\d{1,2}|[零〇一二两兩三四五六七八九十]{1,3}";

function zhNumber(text: string): number | null {
  if (/^\d+$/.test(text)) return Number(text);
  if (text === "十") return 10;
  const tens = /^([一二两兩三四五六七八九])?十([一二三四五六七八九])?$/.exec(text);
  if (tens) return (tens[1] ? ZH_DIGITS[tens[1]] : 1) * 10 + (tens[2] ? ZH_DIGITS[tens[2]] : 0);
  return text.length === 1 && text in ZH_DIGITS ? ZH_DIGITS[text] : null;
}

const ZH_SEASONS: Record<string, number> = { 春: 2, 夏: 5, 秋: 8, 冬: 11 };

interface ZhDate {
  start: number;
  end: number;
  lo: Month;
  hi: Month;
}

function chineseDates(query: string, now: Date): ZhDate[] {
  const reader = new DateReader([], now);
  const { thisMonth, thisYear } = reader;
  const found: ZhDate[] = [];
  const take = (pattern: RegExp, read: (match: RegExpExecArray) => [Month, Month] | null) => {
    const global = new RegExp(pattern.source, "g");
    for (let match = global.exec(query); match; match = global.exec(query)) {
      const start = match.index;
      const end = start + match[0].length;
      if (found.some((date) => start < date.end && end > date.start)) continue;
      const range = read(match);
      if (range) found.push({ start, end, lo: range[0], hi: range[1] });
    }
  };
  const year = (text: string): number | null => {
    const value = Number(text);
    return value >= 1970 && value <= thisYear ? value : null;
  };
  const season = (lo: Month): [Month, Month] => [lo, lo + 2];
  const seasonOf = (name: string, inYear: number | null): [Month, Month] => {
    const first = ZH_SEASONS[name];
    if (inYear !== null) return season(monthOf(inYear, first));
    for (let y = thisYear; ; y--) if (monthOf(y, first) <= thisMonth) return season(monthOf(y, first));
  };
  const seasonEnds = (match: RegExpExecArray): boolean => {
    const rest = query.slice(match.index + match[0].length);
    return !HAS_CJK.test(rest.charAt(0)) || /^[的拍录写里时期中以之到至起前後后和與与或]/.test(rest) || ZH_TYPES.some(([words]) => rest.search(words) === 0);
  };
  const yearWord = (word: string): number | null =>
    word === "今年" || word === "本年" ? thisYear : word === "去年" ? thisYear - 1 : word === "前年" ? thisYear - 2 : null;

  // Most specific first: a match marks its characters as read.
  take(new RegExp(`(\\d{4})\\s*年\\s*(${ZH_NUMBER})\\s*月份?(?:\\s*(?:${ZH_NUMBER})\\s*[日号號])?`), (m) => {
    const y = year(m[1]);
    const month = zhNumber(m[2]);
    return y !== null && month !== null && month >= 1 && month <= 12 ? [monthOf(y, month - 1), monthOf(y, month - 1)] : null;
  });
  take(/(今年|去年|前年|本年)\s*(?:的)?\s*([一二三四五六七八九十]{1,2}|\d{1,2})\s*月份?/, (m) => {
    const y = yearWord(m[1]);
    const month = zhNumber(m[2]);
    return y !== null && month !== null && month >= 1 && month <= 12 ? [monthOf(y, month - 1), monthOf(y, month - 1)] : null;
  });
  take(/(今年|去年|前年|\d{4}\s*年)\s*(?:的)?\s*([春夏秋冬])(?:天|季)/, (m) => {
    if (!seasonEnds(m)) return null;
    const y = yearWord(m[1]) ?? year(m[1].replace(/\D/g, ""));
    return y === null ? null : seasonOf(m[2], y);
  });
  const quarter = (y: number, q: string): [Month, Month] | null => {
    const n = zhNumber(q);
    return n === null || n < 1 || n > 4 ? null : [monthOf(y, (n - 1) * 3), monthOf(y, (n - 1) * 3 + 2)];
  };
  take(new RegExp(`(\\d{4})\\s*年(?:度)?\\s*(?:的)?\\s*${ZH_QUARTER}`), (m) => {
    const y = year(m[1]);
    return y === null ? null : quarter(y, m[2]);
  });
  take(new RegExp(`(今年|去年|前年|本年)\\s*(?:的)?\\s*${ZH_QUARTER}`), (m) => {
    const y = yearWord(m[1]);
    return y === null ? null : quarter(y, m[2]);
  });
  take(/(\d{4})\s*[-_ ]?\s*[Qq]([1-4])(?![\dA-Za-z])/, (m) => {
    const y = year(m[1]);
    return y === null ? null : quarter(y, m[2]);
  });
  take(/(\d{4})\s*年(?:度)?\s*(?:的)?\s*([上下])半年/, (m) => {
    const y = year(m[1]);
    return y === null ? null : m[2] === "上" ? [monthOf(y, 0), monthOf(y, 5)] : [monthOf(y, 6), monthOf(y, 11)];
  });
  take(/(\d{4})\s*年(?:度)?/, (m) => {
    const y = year(m[1]);
    return y === null ? null : [monthOf(y, 0), monthOf(y, 11)];
  });
  take(new RegExp(`(?:最近|近|(?:过去|過去)(?:的)?)\\s*(${ZH_NUMBER})\\s*(天|日|周|週|[个個]?星期|[个個]?[礼禮]拜|[个個]?月|年)`), (m) => {
    const n = zhNumber(m[1]);
    if (n === null || n <= 0) return null;
    const unit = m[2].replace(/^[个個]/, "");
    if (unit === "天" || unit === "日") return [reader.daysBack(n), thisMonth];
    if (unit === "月") return [thisMonth - n, thisMonth];
    if (unit === "年") return [thisMonth - 12 * n, thisMonth];
    return [reader.daysBack(7 * n), thisMonth];
  });
  take(new RegExp(`(${ZH_NUMBER})\\s*(天|日|周|週|[个個]?星期|[个個]?[礼禮]拜|[个個]?月|年)(?:以)?前`), (m) => {
    const n = zhNumber(m[1]);
    if (n === null || n <= 0) return null;
    const unit = m[2].replace(/^[个個]/, "");
    if (unit === "天" || unit === "日") return [reader.daysBack(n), reader.daysBack(n)];
    if (unit === "月") return [thisMonth - n, thisMonth - n];
    if (unit === "年") return [monthOf(thisYear - n, 0), monthOf(thisYear - n, 11)];
    return [reader.daysBack(7 * n), reader.daysBack(7 * n)];
  });
  take(new RegExp(`(${ZH_NUMBER})\\s*月份?`), (m) => {
    const month = zhNumber(m[1]);
    // "3个月" is a length, handled above; "十二月" and "12月" are months.
    if (month === null || month < 1 || month > 12 || /[个個]$/.test(query.slice(0, m.index))) return null;
    const recent = reader.recentMonth(month - 1);
    return [recent, recent];
  });
  take(/([春夏秋冬])(?:天|季)/, (m) => (seasonEnds(m) ? seasonOf(m[1], null) : null));
  take(/今天|今日|今早|今晚|今天上午|今天下午/, () => [thisMonth, thisMonth]);
  take(/昨天|昨日|昨晚/, () => [reader.daysBack(1), reader.daysBack(1)]);
  take(/前天/, () => [reader.daysBack(2), reader.daysBack(2)]);
  take(/(?:这|這|本)(?:[个個])?(?:周末?|週末?|星期|礼拜|禮拜)/, () => [reader.daysBack(7), thisMonth]);
  take(/上(?:[个個])?(?:周末?|週末?|星期|礼拜|禮拜)/, () => [reader.daysBack(14), thisMonth]);
  take(new RegExp(`(?<![\\d一二三四五六七八九十上这本年度的第])${ZH_QUARTER}`), (m) => {
    const n = zhNumber(m[1]);
    if (n === null || n < 1 || n > 4) return null;
    const start = reader.recentMonth((n - 1) * 3);
    return [start, start + 2];
  });
  take(/(?:这|這|本)(?:[个個])?季度/, () => [thisMonth - (thisMonth % 3), thisMonth - (thisMonth % 3) + 2]);
  take(/上(?:[个個])?季度/, () => [thisMonth - (thisMonth % 3) - 3, thisMonth - (thisMonth % 3) - 1]);
  take(/(?:这|這|本)(?:[个個])?月/, () => [thisMonth, thisMonth]);
  take(/上(?:[个個])?月/, () => [thisMonth - 1, thisMonth - 1]);
  take(/今年|本年/, () => [monthOf(thisYear, 0), monthOf(thisYear, 11)]);
  take(/去年/, () => [monthOf(thisYear - 1, 0), monthOf(thisYear - 1, 11)]);
  take(/前年/, () => [monthOf(thisYear - 2, 0), monthOf(thisYear - 2, 11)]);
  take(/最近|近期|近来|最新的/, () => [thisMonth - 6, thisMonth]);
  return found.sort((a, b) => a.start - b.start);
}

const ZH_MADE = /拍攝|錄製|錄影|建立|儲存|下載|修改|拍|摄|录|写|存|保存|下载|收到|收的|发来|发的|发给|做的|做了|建的|创建|修改|改的|截的|截图|扫描/;
const LATIN_KIND = /\b(?:pdf|docx?|xlsx?|pptx?|csv|txt|md|jpe?g|png|gif|heic|mp4|mov|mkv|avi|mp3|wav|flac|m4a)\b/i;
const ZH_ABOUT_DATE =
  /^(?:\d{4}\s*年(?:度)?(?:\s*(?:的)?\s*(?:[春夏秋冬](?:天|季)|第?\s*[一二三四1-4]\s*季(?:度)?|[上下]半年))?|\d{4}\s*[-_ ]?\s*[Qq][1-4]|第?\s*[一二三四1-4]\s*季(?:度)?|[春夏秋冬](?:天|季))$/;

function namesAKind(query: string): boolean {
  const plain = query.replace(ZH_NOT_A_TYPE, " ");
  return LATIN_KIND.test(plain) || ZH_TYPES.some(([words]) => new RegExp(words.source).test(plain));
}

function isAboutDate(query: string, date: { start: number; end: number }): boolean {
  if (!ZH_ABOUT_DATE.test(query.slice(date.start, date.end).trim())) return false;
  if (ZH_MADE.test(query) || namesAKind(query)) return false;
  const after = query.slice(date.end).replace(/^[\s的之]+/, "");
  return [...after.matchAll(/[\u3400-\u9fff]/g)].length >= 2;
}

function readChinese(query: string, now: Date, ignored: Set<string>, asFileTime: Set<string> = new Set()): ChineseReading {
  const taken: [number, number][] = [];
  const isTaken = (start: number, end: number) => taken.some(([s, e]) => start < e && end > s);
  let from: Month | null = null;
  let to: Month | null = null;
  const dateWords: string[] = [];
  const about: ChineseReading["about"] = { words: [], from: null, to: null };

  const dates = chineseDates(query, now).filter((date) => !ignored.has(query.slice(date.start, date.end).toLowerCase()));
  // Two dates joined by 到/至/-/~ make one range; 以前/之前 and 以后/之后/以来/起 make it open.
  for (let at = 0; at < dates.length; at++) {
    const date = dates[at];
    const next = dates[at + 1];
    const between = next ? query.slice(date.end, next.start) : "";
    let lo: Month | null = date.lo;
    let hi: Month | null = date.hi;
    let end = date.end;
    if (next && /^\s*(?:到|至|—|-|~|～)\s*$/.test(between)) {
      hi = next.hi;
      end = next.end;
      at++;
    } else {
      const after = /^\s*(以前|之前|前|以后|以後|之后|之後|后|後|以来|以來|起|开始|開始)/.exec(query.slice(date.end));
      if (after) {
        if (after[1] === "以前" || after[1] === "之前" || after[1] === "前") [lo, hi] = [null, date.lo - 1];
        else if (after[1] === "以后" || after[1] === "之后" || after[1] === "后" || after[1] === "以後" || after[1] === "之後" || after[1] === "後") [lo, hi] = [date.hi + 1, null];
        else hi = null;
        end += after[0].length;
      }
    }
    const said = query.slice(date.start, end).toLowerCase();
    if (!asFileTime.has(said) && isAboutDate(query, { start: date.start, end })) {
      if (about.words.length === 0) [about.from, about.to] = [lo, hi];
      about.words.push(said);
      continue;
    }
    if (dateWords.length === 0) {
      [from, to] = [lo, hi];
    } else {
      from = from === null || lo === null ? null : Math.min(from, lo);
      to = to === null || hi === null ? null : Math.max(to, hi);
    }
    taken.push([date.start, end]);
    dateWords.push(query.slice(date.start, end).toLowerCase());
  }

  const blocked = new Set<number>();
  for (const match of query.matchAll(ZH_NOT_A_TYPE)) for (let i = match.index; i < match.index + match[0].length; i++) blocked.add(i);
  let fileType: Category | null = null;
  const typeWords: string[] = [];
  const kept: [number, number][] = [];
  // Every match of every type word, longest first, so that 会议录音 wins over 录音 inside it.
  const matches: { start: number; end: number; type: Category; keep: boolean }[] = [];
  for (const [pattern, type, keep] of ZH_TYPES) {
    const global = new RegExp(pattern.source, "g");
    for (let match = global.exec(query); match; match = global.exec(query)) {
      matches.push({ start: match.index, end: match.index + match[0].length, type, keep });
    }
  }
  matches.sort((a, b) => b.end - b.start - (a.end - a.start) || a.start - b.start);
  const typed: [number, number][] = [];
  for (const { start, end, type, keep } of matches) {
    if (blocked.has(start) || isTaken(start, end) || typed.some(([s, e]) => start < e && end > s)) continue;
    typed.push([start, end]);
    if (ZH_NOT.test(query.slice(0, start))) continue;
    const word = query.slice(start, end).toLowerCase();
    if (ignored.has(word)) continue;
    if (fileType !== null && fileType !== type) continue;
    fileType = type;
    typeWords.push(word);
    if (keep) kept.push([start, end]);
    else taken.push([start, end]);
  }

  let language: string | null = null;
  const names = Object.keys(LANGUAGE_WORDS).sort((a, b) => b.length - a.length).map(escapeRegExp).join("|");
  const spoken = new RegExp(`(?:用\\s*)?(${names})\\s*(?:写的|寫的|编写的|編寫的|实现的|實作的|代码|程式碼|脚本|腳本|程序|程式|源码|原始碼|源代码)`, "i").exec(query);
  if (spoken && !ignored.has(spoken[1].toLowerCase())) {
    language = LANGUAGE_WORDS[spoken[1].toLowerCase()];
    const start = spoken.index;
    const nameEnd = start + spoken[0].indexOf(spoken[1]) + spoken[1].length;
    if (!isTaken(start, nameEnd)) taken.push([start, nameEnd]);
  }

  const found = taken.length > 0 || fileType !== null;
  let rest = "";
  let at = 0;
  for (const [start, end] of [...taken].sort((a, b) => a[0] - b[0])) {
    if (start >= at) rest += query.slice(at, start) + " ";
    at = Math.max(at, end);
  }
  rest += query.slice(at);
  return { found, fileType, typeWords, from, to, dateWords, language, rest, about };
}

const ZH_LEADING = /^(?:請|幫我|幫忙|給我|搜尋|打開|我們的|這些|這個|那個|有關|關於|與|於|從|裡面的|请|帮我|帮忙|给我|找一下|找找|找到|找|查找|搜索|搜一下|搜|查一下|查|看看|打开|我的|我们的|所有的?|全部的?|一些|那些|这些|那个|这个|有关|关于|和|与|及|在|于|从|里面?的?|中的?|的)+/;
const ZH_TRAILING = /(?:拍攝的|錄製的|錄的|寫的|儲存的|下載的|裡面的|裡|有關的|相關的|與|嗎|拍摄的|拍的|录制的|录的|写的|保存的|下载的|收到的|发的|做的|里面?的?|中的?|里|上的?|有关的|相关的|的|和|与|及|在|吧|呢|吗)+$/;

/** Tidies what is left of a Chinese query: the particles around the words that were read go too. */
function chineseText(text: string): string {
  const pieces = text
    .split(/\s+/)
    .map((piece) => (HAS_CJK.test(piece) ? piece.replace(ZH_LEADING, "").replace(ZH_TRAILING, "") : piece))
    .filter((piece) => piece !== "");
  return cleanQuery(pieces.join(" "));
}

export interface Chosen {
  fileType?: { value: Category | null; words: string[] };
  dates?: { from: Month | null; to: Month | null; words: string[] };
}

const isSaidIn = (said: string[], words: string[]) => said.every((word) => words.includes(word));

export function understandChosen(query: string, now: Date, chosen: Chosen): Understood {
  const type = chosen.fileType;
  const dates = chosen.dates;
  const misread = [
    ...(type && type.value === null ? type.words : []),
    ...(dates && dates.from === null && dates.to === null ? dates.words : []),
  ];
  const fileTime = dates && (dates.from !== null || dates.to !== null) ? dates.words : [];
  const read = understand(query, now, misread, fileTime);
  const result = { ...read };
  if (type && isSaidIn(read.fileTypeWords, type.words)) result.fileType = type.value;
  if (dates && isSaidIn(read.dateWords, dates.words)) {
    result.from = dates.from !== null ? period(dates.from) : null;
    result.to = dates.to !== null ? period(dates.to) : null;
  }
  return result;
}

export function keepChosen(chosen: Chosen, query: string): Chosen {
  const lower = query.toLowerCase();
  const there = (entry?: { words: string[] }) => !entry || entry.words.every((word) => lower.includes(word));
  if (there(chosen.fileType) && there(chosen.dates)) return chosen;
  return { fileType: there(chosen.fileType) ? chosen.fileType : undefined, dates: there(chosen.dates) ? chosen.dates : undefined };
}

function everyReading(query: string, now: Date, words: string[], read: (understood: Understood) => string[]): string[] {
  const all = [...words];
  for (;;) {
    const more = read(understand(query, now, all)).filter((word) => !all.includes(word));
    if (more.length === 0) return all;
    all.push(...more);
  }
}

export function chooseFileType(chosen: Chosen, query: string, now: Date, value: Category | null): Chosen {
  const words = [...(chosen.fileType?.words ?? []), ...understand(query, now).fileTypeWords];
  return {
    ...chosen,
    fileType: { value, words: value === null ? everyReading(query, now, words, (read) => read.fileTypeWords) : words },
  };
}


export function chooseAboutDatesAsFileTime(chosen: Chosen, query: string, now: Date): Chosen {
  const about = understandChosen(query, now, chosen).aboutDates;
  if (!about) return chosen;
  return { ...chosen, dates: { from: about.from?.month ?? null, to: about.to?.month ?? null, words: about.words } };
}


export function dropChosenDates(chosen: Chosen, query: string, now: Date): Chosen {
  return chooseDateEnd(chooseDateEnd(chosen, query, now, "from", null), query, now, "to", null);
}

export function chooseDateEnd(chosen: Chosen, query: string, now: Date, end: "from" | "to", month: Month | null): Chosen {
  const current = understandChosen(query, now, chosen);
  let from = end === "from" ? month : (current.from?.month ?? null);
  let to = end === "to" ? month : (current.to?.month ?? null);
  if (from !== null && to !== null && from > to) {
    if (end === "from") to = from;
    else from = to;
  }
  const words = [...(chosen.dates?.words ?? []), ...understand(query, now).dateWords];
  const open = from === null && to === null;
  return { ...chosen, dates: { from, to, words: open ? everyReading(query, now, words, (read) => read.dateWords) : words } };
}
