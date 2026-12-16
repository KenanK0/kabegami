import { expect, test } from "vitest";
import { keycaps } from "./platform";

test("keycaps follow the system", () => {
  expect(keycaps("Super+Ctrl+W", false)).toEqual(["Win", "Ctrl", "W"]);
  expect(keycaps("Super+Ctrl+W", true)).toEqual(["⌃", "⌘", "W"]);
  expect(keycaps("Shift+Alt+F5", true)).toEqual(["⌥", "⇧", "F5"]);
});
