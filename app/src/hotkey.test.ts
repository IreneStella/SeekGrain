import { describe, expect, it } from "vitest";
import { NONE_HELD, anyHeld, heldAfter, heldFrom, heldKeys, isKeyCode, isModifierCode, hotkeyChangedText, hotkeyMissedText, keyLabel, recordingHint, modifierLabels, shortcutString, type Held } from "./hotkey";

const held = (...on: (keyof Held)[]): Held => ({ ...NONE_HELD, ...Object.fromEntries(on.map((modifier) => [modifier, true])) });

describe("keys", () => {
  it("separates modifiers from the key", () => {
    for (const code of ["ControlLeft", "ControlRight", "AltLeft", "ShiftRight", "MetaLeft"]) {
      expect(isModifierCode(code)).toBe(true);
      expect(isKeyCode(code)).toBe(false);
    }
    for (const code of ["KeyK", "Space", "F5", "Digit1", "ArrowUp"]) expect(isKeyCode(code)).toBe(true);
  });
});

describe("keycaps", () => {
  it("orders modifiers like Rust", () => {
    const all = held("meta", "shift", "alt", "ctrl");
    expect(modifierLabels(all, "windows")).toEqual(["Ctrl", "Alt", "Shift", "Win"]);
    expect(modifierLabels(all, "linux")).toEqual(["Ctrl", "Alt", "Shift", "Super"]);
    expect(modifierLabels(all, "mac")).toEqual(["⌃", "⌥", "⇧", "⌘"]);
    expect(modifierLabels(NONE_HELD, "mac")).toEqual([]);
  });
});

describe("held keys", () => {
  const event = (type: string, code: string, flags: Partial<Record<"ctrlKey" | "altKey" | "shiftKey" | "metaKey", boolean>>) => ({
    type,
    code,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    metaKey: false,
    ...flags,
  });

  it("lets a modifier go on its own key-up, even when the event still says it's held", () => {
    expect(heldAfter(event("keyup", "AltLeft", { altKey: true }))).toEqual(NONE_HELD);
    expect(heldAfter(event("keyup", "ControlRight", { ctrlKey: true, altKey: true }))).toEqual({ ...NONE_HELD, alt: true });
  });

  it("believes Super only from its own keys, not from Alt typed as Meta after Shift", () => {
    const held = heldKeys();
    expect(held(event("keydown", "ShiftLeft", { shiftKey: true }))).toEqual({ ...NONE_HELD, shift: true });
    expect(held(event("keydown", "AltLeft", { shiftKey: true, metaKey: true }))).toEqual({ ...NONE_HELD, shift: true, alt: true });
    expect(held(event("keydown", "MetaLeft", { metaKey: true }))).toEqual({ ...NONE_HELD, meta: true });
    expect(held(event("keydown", "KeyE", { metaKey: true }))).toEqual({ ...NONE_HELD, meta: true });
    expect(held(event("keyup", "MetaLeft", { metaKey: true }))).toEqual(NONE_HELD);
  });

  it("holds a modifier on its own key-down, and leaves other keys to the event", () => {
    expect(heldAfter(event("keydown", "ShiftLeft", {}))).toEqual({ ...NONE_HELD, shift: true });
    expect(heldAfter(event("keyup", "KeyE", { altKey: true }))).toEqual({ ...NONE_HELD, alt: true });
  });
});

describe("hotkeyMissedText", () => {
  const status = {
    active: { keys: ["Alt", "Space"], name: "Alt+Space" },
    chosenIn: { kind: "mesa" as const },
    missed: { keys: ["Ctrl", "Shift", "F"], name: "Ctrl+Shift+F" },
    missedWhy: "Ctrl + Shift + F 已被其他程序占用。",
    caution: null,
  };
  it("says why the chosen shortcut couldn't be registered and what is used instead", () => {
    expect(hotkeyMissedText(status)).toBe("Ctrl + Shift + F 已被其他程序占用。已改用 Alt + Space。");
    expect(hotkeyMissedText({ ...status, active: null })).toBe("Ctrl + Shift + F 已被其他程序占用。目前没有可用的搜索快捷键。");
  });
  it("names the shortcut when no reason was given", () => {
    expect(hotkeyMissedText({ ...status, missedWhy: null })).toBe("搜索快捷键 Ctrl + Shift + F 无法注册。已改用 Alt + Space。");
  });
});

describe("recordingHint", () => {
  it("asks for Ctrl, Alt or Win and then for a key", () => {
    expect(recordingHint(NONE_HELD, false)).toBeNull();
    expect(recordingHint({ ...NONE_HELD, shift: true }, false)).toBe("Shift 之外还需要 Ctrl、Alt 或 Win。");
    expect(recordingHint({ ...NONE_HELD, ctrl: true }, false)).toBe("再按一个字母、数字、功能键或方向键。");
    expect(recordingHint(NONE_HELD, true)).toContain("Ctrl、Alt 或 Win");
  });
});

describe("hotkeyChangedText", () => {
  const now = {
    active: { keys: ["Ctrl", "Alt", "K"], name: "Ctrl+Alt+K" },
    chosenIn: { kind: "mesa" as const },
    missed: null,
    missedWhy: null,
    caution: null,
  };
  it("says the shortcut changed, or that the one in use was chosen again", () => {
    expect(hotkeyChangedText("Ctrl+Shift+Space", now)).toBe("搜索快捷键已改为 Ctrl + Alt + K。");
    expect(hotkeyChangedText(null, now)).toBe("搜索快捷键已改为 Ctrl + Alt + K。");
    expect(hotkeyChangedText("Ctrl+Alt+K", now)).toBe("搜索快捷键仍是 Ctrl + Alt + K，没有改变。");
    expect(hotkeyChangedText("Ctrl+Alt+K", { ...now, active: null })).toBeNull();
  });
});
