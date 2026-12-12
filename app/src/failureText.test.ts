import { describe, expect, it } from "vitest";
import { failureText } from "./failureText";

describe("failure reasons in Chinese", () => {
  it.each([
    ["the picture is damaged or cut off (it ends before the picture does)", "图片已损坏或不完整（文件被截断）"],
    ["it is locked with a password", "文件已加密或受密码保护"],
    ["can't read the PDF (none of its pages could be read)", "无法读取这个 PDF（可能已损坏）"],
    ["寻微的文件解析进程未能启用安全限制，因此没有读取这个文件（x）", "寻微的文件解析进程未能启用安全限制，因此没有读取这个文件（x）"],
    ["it isn't in a folder you chose to index", "不在已选择索引的文件夹中，寻微不会读取"],
    ["the way to it goes through a link or junction out of the chosen folder", "路径经过指向所选文件夹以外的链接或联接点，已拒绝读取"],
    ["the folder was removed, but 3 saved previews couldn't be deleted", "文件夹已移出索引，但部分预览缓存未能删除"],
    ["something new", "无法索引（something new）"],
  ])("%s", (reason, text) => expect(failureText(reason)).toBe(text));
});
