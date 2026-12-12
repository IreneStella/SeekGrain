import { describe, expect, it } from "vitest";
import { middleCuts } from "./pathCut";

const joined = (cuts: string[][]) => cuts.map((parts) => parts.join(""));

describe("middleCuts", () => {
  it("shortens the middle of a long path", () => {
    expect(joined(middleCuts(String.raw`C:\Users\guest\Downloads\mesa-windows-test\testdata\commons\devanagari`))).toEqual([
      String.raw`C:\Users\guest\Downloads\mesa-windows-test\testdata\commons\devanagari`,
      String.raw`C:\Users\guest\Downloads\…\testdata\commons\devanagari`,
      String.raw`C:\Users\guest\Downloads\…\commons\devanagari`,
      String.raw`C:\Users\guest\Downloads\…\devanagari`,
    ]);
  });
});
