import { expect, test, vi } from "vitest";
import { Commands, describe as describeShortcut, matches } from "./commands.svelte";

const key = (key: string, held: Partial<KeyboardEvent> = {}) =>
  ({
    key,
    code: "",
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    ...held,
  }) as KeyboardEvent;

test("shortcuts match exactly what is held", () => {
  expect(matches("Mod+P", key("p", { metaKey: true }), true)).toBe(true);
  expect(matches("Mod+P", key("p", { ctrlKey: true }), false)).toBe(true);
  expect(matches("Mod+P", key("p", { ctrlKey: true }), true)).toBe(false);
  expect(matches("Mod+P", key("P", { metaKey: true, shiftKey: true }), true)).toBe(false);
  const shifted = { code: "Backslash", ctrlKey: true, shiftKey: true };
  expect(matches("Mod+Shift+\\", key("|", shifted), false)).toBe(true);
  expect(matches("Ctrl+Tab", key("Tab", { ctrlKey: true }), true)).toBe(true);
});

test("shortcuts are written as the computer does", () => {
  expect(describeShortcut("Mod+Shift+P", true)).toBe("⇧⌘P");
  expect(describeShortcut("Mod+Alt+ArrowLeft", false)).toBe("Ctrl+Alt+←");
});

test("commands come and go, and only those that apply are offered", () => {
  const commands = new Commands();
  const run = vi.fn();
  const stop = commands.register([
    { id: "b", name: "B", run, shortcut: "F2" },
    { id: "a", name: "A", run, when: () => false, shortcut: "F3" },
  ]);
  expect(commands.available.map(({ id }) => id)).toEqual(["b"]);
  expect(commands.press(key("F2"))).toBe(true);
  expect(commands.press(key("F3"))).toBe(false);
  expect(run).toHaveBeenCalledOnce();
  stop();
  expect(commands.available).toEqual([]);
});

test("a command can have other shortcuts, be run by id, or stay out of the palette", () => {
  const commands = new Commands();
  const run = vi.fn();
  commands.register([{ id: "a", name: "A", run, also: ["F4"], hidden: true }]);
  expect(commands.available).toEqual([]);
  expect(commands.press(key("F4"))).toBe(true);
  commands.run("a");
  commands.run("none");
  expect(run).toHaveBeenCalledTimes(2);
});
