import { expect, test } from "vitest";
import { keysText, shortcutOf } from "./keys";

const press = (keyCode: number, held = "") =>
  ({ keyCode, ctrlKey: held.includes("c"), altKey: held.includes("a"), shiftKey: held.includes("s"), metaKey: held.includes("w") });

test("a shortcut never takes an ordinary key away", () => {
  expect(shortcutOf(press(65, "ca"), false)).toEqual({ keys: "Ctrl+Alt+KeyA" });
  expect(shortcutOf(press(49, "cs"), false)).toEqual({ keys: "Ctrl+Shift+Digit1" });
  expect(shortcutOf(press(124), false)).toEqual({ keys: "F13" });
  expect(shortcutOf(press(17, "c"), false)).toBeNull();
  for (const p of [press(65), press(67, "c"), press(115, "a"), press(13, "ca"), press(65, "caw")])
    expect(shortcutOf(p, false)).toHaveProperty("problem");
  expect(shortcutOf(press(48), true)).toHaveProperty("problem");
  expect(keysText("Ctrl+Shift+Digit1")).toBe("Ctrl + Maj + 1");
});
