import { expect, test } from "vitest";
import { describeApp } from "./app-info";

test("shows the name and version the core reports", async () => {
  expect(await describeApp(async () => ({ name: "NOMOJI", version: "1.2.3" }))).toBe(
    "NOMOJI 1.2.3",
  );
});

test("shows why the core could not be reached", async () => {
  expect(await describeApp(() => Promise.reject("no IPC"))).toBe(
    "Could not reach the NOMOJI core: no IPC",
  );
});
