import { describe, expect, it } from "vitest";
import { belowOwner, describeAdded, folderName, needsAttention, ownerOf, pathKey, sayingAlso } from "./folderReport";

const none = { added: [], rescanned: [], covered: [], absorbed: [], refused: [], aliased: [] };

describe("folderName", () => {
  it("names the folder, or the drive", () => {
    expect(folderName("D:\\资料\\报告")).toBe("报告");
    expect(folderName("D:\\资料\\")).toBe("资料");
    expect(folderName("D:\\")).toBe("D:\\");
  });
});

describe("describeAdded", () => {
  it("says what became of each folder", () => {
    const lines = describeAdded({
      added: ["D:\\a\\docs"],
      rescanned: ["D:\\photos"],
      covered: [
        ["D:\\photos\\2024", "D:\\photos"],
        ["D:\\a\\docs\\inner", "D:\\a\\docs"],
      ],
      absorbed: [["D:\\a\\docs\\inner", "D:\\a\\docs"]],
      refused: [["C:\\Windows", "无法索引：这是系统、程序或敏感数据所在的位置。"]],
      aliased: [],
    });
    expect(lines.map((line) => line.text)).toEqual([
      "已添加“docs”，开始索引。",
      "原有的“inner”已并入“docs”，已索引的内容保留。",
      "“2024”已包含在“photos”中，无需重复添加。",
      "“photos”已在索引中，将只检查其中的变化。",
      "“Windows”未添加。无法索引：这是系统、程序或敏感数据所在的位置。",
    ]);
    expect(lines.map((line) => line.refused)).toEqual([false, false, false, false, true]);
  });
  it("shortens a long list", () => {
    const [line] = describeAdded({ ...none, added: ["D:\\1", "D:\\2", "D:\\3", "D:\\4"] });
    expect(line.text).toBe("已添加“1”、“2”、“3”等 4 个文件夹，开始索引。");
  });
  it("names a folder added through another name by its real place", () => {
    const lines = describeAdded({ ...none, added: ["D:\\real\\docs"], aliased: [["D:\\link", "D:\\real\\docs"]] });
    expect(lines[1].text).toBe("“link”是“D:\\real\\docs”的另一个名称（链接、联接点、短名称或映射的驱动器），已按实际位置添加。");
    expect(needsAttention(lines)).toBe(false);
  });
  it("keeps a notice with a refusal until it is closed", () => {
    expect(needsAttention(describeAdded({ ...none, added: ["D:\\a"] }))).toBe(false);
    expect(needsAttention(describeAdded({ ...none, added: ["D:\\a"], refused: [["C:\\Windows", "无法索引。"]] }))).toBe(true);
  });
});

describe("exclusions by folder", () => {
  const roots = ["D:\\Photos", "D:\\Photos\\2024", "E:\\", "D:\\Photo"];
  it("compares paths as Windows does", () => {
    expect(pathKey("d:/Photos/")).toBe("d:\\photos");
    expect(pathKey("\\\\?\\D:\\Photos")).toBe("d:\\photos");
    expect(pathKey("E:\\")).toBe("e:\\");
  });
  it("finds the innermost folder holding an exclusion", () => {
    expect(ownerOf("D:\\photos\\2024\\raw", roots)).toBe("D:\\Photos\\2024");
    expect(ownerOf("D:\\Photos\\2023", roots)).toBe("D:\\Photos");
    expect(ownerOf("D:\\Photography\\x", roots)).toBeNull();
    expect(ownerOf("E:\\tmp", roots)).toBe("E:\\");
    expect(ownerOf("D:\\Photos", roots)).toBeNull();
  });
  it("shows an exclusion below its folder", () => {
    expect(belowOwner("D:\\Photos\\2024\\草稿", "D:\\Photos")).toBe("2024\\草稿");
    expect(belowOwner("E:\\tmp", "E:\\")).toBe("tmp");
  });
});

describe("sayingAlso", () => {
  const failed = { text: "无法读取已索引的文件夹。磁盘错误", refused: true };
  it("adds a failed reading beside a refusal instead of replacing it", () => {
    const refusal = [{ text: "无法排除 x：它属于已索引的“B”。", refused: true }];
    expect(sayingAlso(refusal, failed)).toEqual([...refusal, failed]);
  });
  it("says it alone when nothing is shown, and only once", () => {
    expect(sayingAlso(null, failed)).toEqual([failed]);
    expect(sayingAlso([failed], failed)).toBeNull();
  });
  it("keeps a plain confirmation and makes the whole notice stay", () => {
    const added = [{ text: "已添加“照片”。", refused: false }];
    const lines = sayingAlso(added, failed)!;
    expect(lines[0]).toEqual(added[0]);
    expect(needsAttention(lines)).toBe(true);
  });
});
