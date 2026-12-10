import { expect, test } from "vitest";
import { count } from "./count";

test("counts what is written", () => {
  expect(count("# One two\n\nthree\nfour 👍\n\n\n- five\n")).toEqual({
    words: 5,
    characters: 22,
    paragraphs: 3,
  });
  expect(count("---\r\ntitle: x\r\n---\r\na\r\n\r\nb")).toEqual({
    words: 2,
    characters: 2,
    paragraphs: 2,
  });
  expect(count("")).toEqual({ words: 0, characters: 0, paragraphs: 0 });
});
