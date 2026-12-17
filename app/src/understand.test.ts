import { describe, expect, it } from "vitest";
import type { Category } from "./api";
import { chooseDateEnd, chooseFileType, chooseAboutDatesAsFileTime, dropChosenDates, keepChosen, monthOf, understand, understandChosen, type Chosen, setCodeProjects } from "./understand";

const NOW = new Date(2026, 10, 2, 12);

// The rows name months as written in English ("Dec 2021"); the labels shown are Chinese.
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
function zh(label: string | null): string | null {
  const match = label?.match(/^([A-Z][a-z]{2}) (\d{4})$/);
  return match ? `${match[2]}年${MONTHS.indexOf(match[1]) + 1}月` : label;
}

type Row = [query: string, fileType: Category | null, from: string | null, to: string | null, text: string];

function check(rows: Row[]) {
  it.each(rows)("%s", (query, fileType, from, to, text) => {
    const understood = understand(query, NOW);
    expect({
      fileType: understood.fileType,
      from: understood.from?.label ?? null,
      to: understood.to?.label ?? null,
      text: understood.text,
    }).toEqual({ fileType, from: zh(from), to: zh(to), text });
  });
}

function checkDates(rows: [query: string, from: string | null, to: string | null][]) {
  it.each(rows)("%s", (query, from, to) => {
    const understood = understand(query, NOW);
    expect([understood.from?.label ?? null, understood.to?.label ?? null]).toEqual([zh(from), zh(to)]);
  });
}

function checkTypes(rows: [query: string, fileType: Category | null][]) {
  it.each(rows)("%s", (query, fileType) => {
    expect(understand(query, NOW).fileType).toEqual(fileType);
  });
}

describe("examples", () => {
  check([
    ["My beach photo from 2023 with a sandcastle", "image", "Jan 2023", "Dec 2023", "beach with a sandcastle"],
    ["invoices before 2023", null, null, "Dec 2022", "invoices"],
    ["2020 or later tax pdf", "document", "Jan 2020", null, "tax"],
    ["videos of the dog from last year", "video", "Jan 2025", "Dec 2025", "dog"],
    ["photos from July", "image", "Jul 2026", "Jul 2026", ""],
    ["photo of a contract", "image", null, null, "contract"],
    ["video game poster", null, null, null, "video game poster"],
    ["1984 by George Orwell", null, null, null, "1984 by George Orwell"],
    ["what may be a receipt", null, null, null, "what may be a receipt"],
    ["before 2023", null, null, "Dec 2022", ""],
    ["2020 or later", null, "Jan 2020", null, ""],
  ]);
});

describe("years", () => {
  checkDates([
    ["from 2023", "Jan 2023", "Dec 2023"],
    ["in 2023", "Jan 2023", "Dec 2023"],
    ["during 2023", "Jan 2023", "Dec 2023"],
    ["beach 2023", "Jan 2023", "Dec 2023"],
    ["2023 beach", "Jan 2023", "Dec 2023"],
    ["2023", "Jan 2023", "Dec 2023"],
    ["(2023)", "Jan 2023", "Dec 2023"],
    ["beach, 2023", "Jan 2023", "Dec 2023"],
    ["beach,2023", "Jan 2023", "Dec 2023"],
    ["beach '23", "Jan 2023", "Dec 2023"],
    ["beach ’23", "Jan 2023", "Dec 2023"],
    ["from '99", "Jan 1999", "Dec 1999"],
    ["in the year 2019", "Jan 2019", "Dec 2019"],
    ["year 2019", "Jan 2019", "Dec 2019"],
    ["photos of 2023", "Jan 2023", "Dec 2023"],
    ["from 1975", "Jan 1975", "Dec 1975"],
    ["2001", "Jan 2001", "Dec 2001"],
    ["in 2026", "Jan 2026", "Dec 2026"],
    ["2019 and 2021", "Jan 2019", "Dec 2021"],
    ["in 2019 or 2020", "Jan 2019", "Dec 2020"],
    ["2018, 2019, 2020", "Jan 2018", "Dec 2020"],
  ]);
});

describe("numbers that aren't years", () => {
  checkDates([
    ["2000 people", null, null],
    ["in 2000 words", null, null],
    ["from 2000 dollars", null, null],
    ["before 2000 people", null, null],
    ["over 2000 calories", null, null],
    ["iphone 2020", null, null],
    ["windows 2000", null, null],
    ["office 2019 installer", null, null],
    ["class of 2020", null, null],
    ["blade runner 2049", null, null],
    ["from 2049", null, null],
    ["1984", null, null],
    ["page 2020", null, null],
    ["room 2021", null, null],
    ["version 2021", null, null],
    ["$2023", null, null],
    ["#2023", null, null],
    ["2023%", null, null],
    ["2,023", null, null],
    ["20234", null, null],
    ["202", null, null],
    ["in 20", null, null],
    ["from 19", null, null],
    ["2019 honda civic", null, null],
    ["tesla 2021", null, null],
    ["tax return 2023", null, null],
    ["annual report 2022", null, null],
    ["invoice 2021", null, null],
    ["w2 2023", null, null],
    ["essay about 2020", null, null],
    ["vitamin c 2020 study", "Jan 2020", "Dec 2020"],
    ["blog post 2023", "Jan 2023", "Dec 2023"],
    ["3/4", null, null],
    ["12/25", null, null],
    ["555-2021", null, null],
    ["top 10", null, null],
    ["apollo 13", null, null],
    ["area 51", null, null],
    ["iphone 12", null, null],
  ]);
});

describe("ranges", () => {
  checkDates([
    ["between 2019 and 2021", "Jan 2019", "Dec 2021"],
    ["between 2019 & 2021", "Jan 2019", "Dec 2021"],
    ["between march 2019 and june 2021", "Mar 2019", "Jun 2021"],
    ["between march and june 2023", "Mar 2023", "Jun 2023"],
    ["from 2019 to 2021", "Jan 2019", "Dec 2021"],
    ["from 2019 until 2021", "Jan 2019", "Dec 2021"],
    ["from 2019 through 2021", "Jan 2019", "Dec 2021"],
    ["2019 to 2021", "Jan 2019", "Dec 2021"],
    ["2019 - 2021", "Jan 2019", "Dec 2021"],
    ["2019 – 2021", "Jan 2019", "Dec 2021"],
    ["2019-2021", "Jan 2019", "Dec 2021"],
    ["2019–2021", "Jan 2019", "Dec 2021"],
    ["2019-20", "Jan 2019", "Dec 2020"],
    ["2021 to 2019", "Jan 2019", "Dec 2021"],
    ["during 2019 to 2021", "Jan 2019", "Dec 2021"],
    ["march to june 2023", "Mar 2023", "Jun 2023"],
    ["march-june 2023", "Mar 2023", "Jun 2023"],
    ["jan-mar 2022", "Jan 2022", "Mar 2022"],
    ["from march to june", "Mar 2026", "Jun 2026"],
    ["from december to february", "Dec 2025", "Feb 2026"],
    ["december 2022 to february 2023", "Dec 2022", "Feb 2023"],
    ["december to february 2023", "Dec 2022", "Feb 2023"],
    ["march 2022 to june", "Mar 2022", "Jun 2022"],
    ["last year to this year", "Jan 2025", "Dec 2026"],
  ]);
});

describe("months", () => {
  checkDates([
    ["march 2021", "Mar 2021", "Mar 2021"],
    ["mar 2021", "Mar 2021", "Mar 2021"],
    ["March, 2021", "Mar 2021", "Mar 2021"],
    ["march of 2021", "Mar 2021", "Mar 2021"],
    ["march '21", "Mar 2021", "Mar 2021"],
    ["sept 2021", "Sep 2021", "Sep 2021"],
    ["sep 2021", "Sep 2021", "Sep 2021"],
    ["jan. 2021", "Jan 2021", "Jan 2021"],
    ["2021 march", "Mar 2021", "Mar 2021"],
    ["may 2019 trip", "May 2019", "May 2019"],
    ["in may", "May 2026", "May 2026"],
    ["in november", "Nov 2026", "Nov 2026"],
    ["in december", "Dec 2025", "Dec 2025"],
    ["during april", "Apr 2026", "Apr 2026"],
    ["from july", "Jul 2026", "Jul 2026"],
    ["last march", "Mar 2026", "Mar 2026"],
    ["this march", "Mar 2026", "Mar 2026"],
    ["last november", "Nov 2025", "Nov 2025"],
    ["last december", "Dec 2025", "Dec 2025"],
    ["march 5", "Mar 2026", "Mar 2026"],
    ["march 5th", "Mar 2026", "Mar 2026"],
    ["on march 5", "Mar 2026", "Mar 2026"],
    ["march 5 2021", "Mar 2021", "Mar 2021"],
    ["march 5, 2021", "Mar 2021", "Mar 2021"],
    ["march 5th, 2021", "Mar 2021", "Mar 2021"],
    ["5 march 2021", "Mar 2021", "Mar 2021"],
    ["5th of march 2021", "Mar 2021", "Mar 2021"],
    ["on 5 march", "Mar 2026", "Mar 2026"],
    ["03/2021", "Mar 2021", "Mar 2021"],
    ["3/2021", "Mar 2021", "Mar 2021"],
    ["2021-03", "Mar 2021", "Mar 2021"],
    ["2021/03", "Mar 2021", "Mar 2021"],
    ["2021-03-15", "Mar 2021", "Mar 2021"],
    ["2021/03/15", "Mar 2021", "Mar 2021"],
    ["03/15/2021", "Mar 2021", "Mar 2021"],
    ["15/03/2021", "Mar 2021", "Mar 2021"],
    ["03/05/2021", "Mar 2021", "May 2021"],
    ["03/15/21", "Mar 2021", "Mar 2021"],
    ["december photos", "Dec 2025", "Dec 2025"],
    ["photos december", "Dec 2025", "Dec 2025"],
    ["july videos", "Jul 2026", "Jul 2026"],
  ]);
});

describe("types", () => {
  checkTypes([
    ["photo", "image"],
    ["Photos", "image"],
    ["PHOTOS", "image"],
    ["photograph", "image"],
    ["pic", "image"],
    ["pics", "image"],
    ["picture", "image"],
    ["image", "image"],
    ["jpg", "image"],
    ["jpeg", "image"],
    ["png", "image"],
    ["heic", "image"],
    ["screenshot", "image"],
    ["selfie", "image"],
    ["meme", "image"],
    ["wallpaper", "image"],
    ["gif", "image"],
    ["video", "video"],
    ["vid", "video"],
    ["mp4", "video"],
    ["mts", "video"],
    ["wmv", "video"],
    ["mov", "video"],
    ["mkv", "video"],
    ["movie", "video"],
    ["footage", "video"],
    ["vlog", "video"],
    ["screen recording", "video"],
    ["video clip", "video"],
    ["music video", "video"],
    ["audio", "audio"],
    ["mp3", "audio"],
    ["amr", "audio"],
    ["wav", "audio"],
    ["flac", "audio"],
    ["song", "audio"],
    ["music", "audio"],
    ["podcast", "audio"],
    ["audiobook", "audio"],
    ["audio book", "audio"],
    ["voice memo", "audio"],
    ["voice note", "audio"],
    ["voice recording", "audio"],
    ["sound file", "audio"],
    ["document", "document"],
    ["doc", "document"],
    ["docs", "document"],
    ["docx", "document"],
    ["xlsx", "document"],
    ["pptx", "document"],
    ["rtf", "document"],
    ["odt", "document"],
    ["ods", "document"],
    ["odp", "document"],
    ["epub", "document"],
    ["spreadsheet", "document"],
    ["pdf", "document"],
    ["pdfs", "document"],
    ["txt", "document"],
    ["text file", "document"],
    ["word doc", "document"],
    ["word document", "document"],
    ["resume", "document"],
    ["cv", "document"],
    ["essay", "document"],
    ["thesis", "document"],
    ["cover letter", "document"],
    ["report.pdf", "document"],
    ["beach.jpg", "image"],
    ["song.mp3", "audio"],
    [".pdf", "document"],
  ]);
});

describe("remaining text", () => {
  check([
    ["a dog on a beach", null, null, null, "a dog on a beach"],
    ["  a dog  on a beach ", null, null, null, "a dog on a beach"],
    ["The Beach", null, null, null, "The Beach"],
    ["with a sandcastle", null, null, null, "with a sandcastle"],
    ["what's in the box?", null, null, null, "what's in the box?"],
    ["C++ tutorial", null, null, null, "C++ tutorial"],
    ["my dog", null, null, null, "dog"],
    ["our house", null, null, null, "house"],
    ["find my dog", null, null, null, "dog"],
    ["find me the dog", null, null, null, "dog"],
    ["show me a dog on a beach", null, null, null, "dog on a beach"],
    ["search for dogs", null, null, null, "dogs"],
    ["looking for dogs", null, null, null, "dogs"],
    ["I'm looking for my dog", null, null, null, "dog"],
    ["i’m looking for my dog", null, null, null, "dog"],
    ["where is my passport", null, null, null, "passport"],
    ["where's my passport", null, null, null, "passport"],
    ["can you find my passport", null, null, null, "passport"],
    ["please find my passport", null, null, null, "passport"],
    ["the", null, null, null, "the"],
    ["my", null, null, null, "my"],
    ["find", null, null, null, "find"],
    ["find the", null, null, null, "find the"],
    ["show me", null, null, null, "show me"],
    ["man without a hat", null, null, null, "man without a hat"],
    ["dog on a car photo", "image", null, null, "dog on a car"],
    ["no people beach photo", "image", null, null, "no people beach"],
    ["photo of me", "image", null, null, "me"],
    ["photos of my dog", "image", null, null, "dog"],
    ["a photo of a dog", "image", null, null, "dog"],
    ["dog in a photo", "image", null, null, "dog"],
    ["the photo I took of my dog", "image", null, null, "dog"],
    ["photos we took at the beach", "image", null, null, "at the beach"],
    ["photo that i took in 2023", "image", "Jan 2023", "Dec 2023", ""],
    ["photo taken in 2023 at the beach", "image", "Jan 2023", "Dec 2023", "at the beach"],
    ["beach photo of a sandcastle", "image", null, null, "beach a sandcastle"],
    ["pdf about the lease", "document", null, null, "lease"],
    ["pdf of my lease from march 2021", "document", "Mar 2021", "Mar 2021", "lease"],
    ["video about cats", "video", null, null, "cats"],
    ["cats video", "video", null, null, "cats"],
    ["photos with sandcastles", "image", null, null, "sandcastles"],
    ["photos", "image", null, null, ""],
    ["my photos", "image", null, null, ""],
    ["photos of", "image", null, null, ""],
    ["find my photos from 2023", "image", "Jan 2023", "Dec 2023", ""],
    ["show me all videos", "video", null, null, ""],
    ["image file", "image", null, null, ""],
    ["pdf files from 2020", "document", "Jan 2020", "Dec 2020", ""],
    ["beach, from 2023, sandcastle", null, "Jan 2023", "Dec 2023", "beach sandcastle"],
    ["beach 2023 - sandcastle", null, "Jan 2023", "Dec 2023", "beach - sandcastle"],
    ["sandcastle - 2023", null, "Jan 2023", "Dec 2023", "sandcastle"],
    ["beach back in 2019", null, "Jan 2019", "Dec 2019", "beach"],
    ["beach way back in 2019", null, "Jan 2019", "Dec 2019", "beach"],
    ["last modified in 2019 budget", null, "Jan 2019", "Dec 2019", "budget"],
    ["my screenshots from 2023", "image", "Jan 2023", "Dec 2023", "screenshots"],
    ["screenshot of an error", "image", null, null, "screenshot of an error"],
    ["selfie at the beach", "image", null, null, "selfie at the beach"],
    ["song from 2020", "audio", "Jan 2020", "Dec 2020", "song"],
    ["jazz music", "audio", null, null, "jazz music"],
    ["my resume", "document", null, null, "resume"],
    ["report.pdf", "document", null, null, "report.pdf"],
    ["2020 before march", null, "Jan 2020", "Dec 2020", "before march"],
    ["Beach Photo from 2023 with a Sandcastle", "image", "Jan 2023", "Dec 2023", "Beach with a Sandcastle"],
  ]);
});

describe("Chinese", () => {
  check([
    ["本周的狗的照片", "image", "Oct 2026", "Nov 2026", "狗"],
    ["去年在海边拍的视频", "video", "Jan 2025", "Dec 2025", "海边"],
    ["2023年的合同 PDF", "document", "Jan 2023", "Dec 2023", "合同"],
    ["上个月的会议录音", "audio", "Oct 2026", "Oct 2026", "会议录音"],
    ["2024年3月的发票", "document", "Mar 2024", "Mar 2024", "发票"],
    ["三月份的截图", "image", "Mar 2026", "Mar 2026", "截图"],
    ["最近三个月的文档", "document", "Aug 2026", "Nov 2026", ""],
    ["2022年以前的照片", "image", null, "Dec 2021", ""],
    ["2021年到2023年的报告", "document", "Jan 2021", "Dec 2023", "报告"],
    ["今年夏天的照片", "image", "Jun 2026", "Aug 2026", ""],
    ["秋季运动会哪天举行", null, null, null, "秋季运动会哪天举行"],
    ["春季学期的课程表", null, null, null, "春季学期的课程表"],
    ["秋天拍的照片", "image", "Sep 2026", "Nov 2026", ""],
    ["冬天 视频", "video", "Dec 2025", "Feb 2026", ""],
    ["昨天下载的 PDF", "document", "Nov 2026", "Nov 2026", ""],
    ["两年前的视频", "video", "Jan 2024", "Dec 2024", ""],
    ["我的猫的照片", "image", null, null, "猫"],
  ]);
  checkTypes([
    ["视频通话记录", null],
    ["不是照片的扫描件", null],
    ["Python 代码 解析配置", "code"],
    ["用 Rust 写的 网络请求", "code"],
  ]);
  it("keeps numbered diagnostic codes in the query without inferring a source file", () => {
    for (const query of ["错误代码：E-72", "故障代码 P0300"]) {
      const read = understand(query, NOW);
      expect([read.fileType, read.text]).toEqual([null, query]);
    }
    expect(understand("源代码 425", NOW).fileType).toBe("code");
    expect(understand("图片 故障代码 9", NOW).fileType).toBe("image");
    const query = "错误代码 0xC017";
    const explicit = understandChosen(query, NOW, chooseFileType({}, query, NOW, "code"));
    expect([explicit.fileType, explicit.text]).toEqual(["code", query.toLowerCase()]);
  });
  it("reads the language", () => {
    expect(understand("用 Rust 写的 网络请求", NOW).language).toBe("Rust");
  });
  it("leaves plain Chinese text alone", () => {
    for (const query of ["季度预算审批流程", "密码学导论", "国庆节放假安排", "型号 RTX-5060 驱动"]) {
      const read = understand(query, NOW);
      expect([read.fileType, read.from, read.to, read.text]).toEqual([null, null, null, query]);
    }
  });
  it("keeps chosen Chinese words", () => {
    const chosen = chooseFileType({}, "本周的狗的照片", NOW, null);
    expect(understandChosen("本周的狗的照片", NOW, chosen).fileType).toBeNull();
    expect(keepChosen(chosen, "本周的狗的照片")).toEqual(chosen);
  });
});

describe("dropping the dates", () => {
  it("searches the date words as words", () => {
    const query = "2024年收到的各地区销售额";
    expect(understand(query, NOW).from).not.toBeNull();
    const chosen = dropChosenDates({}, query, NOW);
    const read = understandChosen(query, NOW, chosen);
    expect(read.from).toBeNull();
    expect(read.to).toBeNull();
    expect(read.text).toContain("2024");
    expect(keepChosen(chosen, query)).toEqual(chosen);
  });

  it("keeps the type", () => {
    const query = "去年的照片";
    const read = understandChosen(query, NOW, dropChosenDates({}, query, NOW));
    expect(read.fileType).toBe("image");
    expect(read.from).toBeNull();
  });
});

describe("dates the file is about", () => {
  it("reads a year followed by what it is about as content, not as the file's time", () => {
    const query = "2024年第三季度各地区的销售额";
    const read = understand(query, NOW);
    expect([read.from, read.to, read.dateWords]).toEqual([null, null, []]);
    expect(read.text).toContain("2024年第三季度");
    expect(read.aboutDates?.words).toEqual(["2024年第三季度"]);
    expect([read.aboutDates?.from?.label, read.aboutDates?.to?.label]).toEqual(["2024年7月", "2024年9月"]);
  });

  it("reads a season with no year as content", () => {
    const read = understand("夏天的蝉鸣", NOW);
    expect(read.from).toBeNull();
    expect(read.text).toBe("夏天的蝉鸣");
    expect(read.aboutDates?.words).toEqual(["夏天"]);
  });

  it("keeps the file's time where a kind of file, making it, or a relative date says so", () => {
    for (const query of ["2023年的照片", "2021年拍的全家福", "2020年写的读书笔记", "去年的PPT", "上个月的会议纪要", "2023年秋天的视频", "2024年"]) {
      const read = understand(query, NOW);
      expect(read.from ?? read.to, query).not.toBeNull();
      expect(read.aboutDates, query).toBeNull();
    }
  });

  it("filters by a content date in one click, and drops it again", () => {
    const query = "2024年第三季度各地区的销售额";
    const asFileTime = chooseAboutDatesAsFileTime({}, query, NOW);
    const filtered = understandChosen(query, NOW, asFileTime);
    expect([filtered.from?.label, filtered.to?.label]).toEqual(["2024年7月", "2024年9月"]);
    expect(filtered.text).not.toContain("2024");
    expect(filtered.text).not.toContain("季度");
    expect(filtered.aboutDates).toBeNull();
    const dropped = understandChosen(query, NOW, dropChosenDates(asFileTime, query, NOW));
    expect([dropped.from, dropped.to]).toEqual([null, null]);
    expect(dropped.text).toContain("2024");
  });
});

describe("quarters and halves of a year", () => {
  const range = (query: string) => {
    const read = understand(query, NOW);
    const at = read.aboutDates ?? read;
    return [at.from?.label ?? null, at.to?.label ?? null];
  };

  it("reads each way of saying a quarter as its three months", () => {
    expect(range("2024年第三季度的销售额")).toEqual(["2024年7月", "2024年9月"]);
    expect(range("2024年三季度销售额")).toEqual(["2024年7月", "2024年9月"]);
    expect(range("2024年第1季度的报表")).toEqual(["2024年1月", "2024年3月"]);
    expect(range("2023年度第四季度总结")).toEqual(["2023年10月", "2023年12月"]);
    expect(range("2024Q3 销售额")).toEqual(["2024年7月", "2024年9月"]);
    expect(range("2024 Q2 财报")).toEqual(["2024年4月", "2024年6月"]);
    expect(range("去年第二季度的照片")).toEqual(["2025年4月", "2025年6月"]);
    expect(range("今年第一季度的会议纪要")).toEqual(["2026年1月", "2026年3月"]);
  });

  it("doesn't also read the year of a content quarter as the file's time", () => {
    for (const query of ["2024 Q2 财报", "2023 Q1 财务预算", "2024年第三季度的销售额", "2024Q3 销售额"]) {
      const read = understand(query, NOW);
      expect([read.from, read.to], query).toEqual([null, null]);
      expect(read.aboutDates, query).not.toBeNull();
    }
  });

  it("reads a half year as its six months", () => {
    expect(range("2024年上半年的销售额")).toEqual(["2024年1月", "2024年6月"]);
    expect(range("2024年下半年的照片")).toEqual(["2024年7月", "2024年12月"]);
  });

  it("reads a quarter with no year as the latest one begun", () => {
    // NOW is November 2026: the third quarter is this year's, ...
    expect(range("第三季度的照片")).toEqual(["2026年7月", "2026年9月"]);
    // ... and so is the fourth, which has begun.
    expect(range("第四季度的照片")).toEqual(["2026年10月", "2026年12月"]);
  });

  it("keeps a content quarter in the words and filters by exactly it when chosen", () => {
    const query = "2024年第三季度各地区的销售额";
    const read = understand(query, NOW);
    expect([read.from, read.to]).toEqual([null, null]);
    const chosen = understandChosen(query, NOW, chooseAboutDatesAsFileTime({}, query, NOW));
    expect(chosen.from?.start).toBe(new Date(2024, 6, 1).getTime());
    expect(chosen.to?.end).toBe(new Date(2024, 9, 1).getTime());
  });

  it("files said to be made then are filtered by the quarter at once", () => {
    const read = understand("2024年第三季度拍的照片", NOW);
    expect([read.from?.label, read.to?.label]).toEqual(["2024年7月", "2024年9月"]);
    expect(read.aboutDates).toBeNull();
  });

  it("leaves words that only look like dates alone", () => {
    for (const query of ["季度预算审批流程", "Q3 型号 RTX-5060", "版本 2024.3 更新说明"]) {
      const read = understand(query, NOW);
      expect([read.from, read.to, read.aboutDates], query).toEqual([null, null, null]);
    }
    // A year that isn't one yet is a number.
    const later = understand("2031年第三季度规划", NOW);
    expect([later.from, later.to, later.aboutDates]).toEqual([null, null, null]);
  });
});
