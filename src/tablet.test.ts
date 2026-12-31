import { expect, test } from "vitest";
import { COLORS, firstFree, ink, least, move, put, remove } from "./tablet";
import type { PadButton, Tablet } from "./types";

const b = (row: number, col: number, target: string): PadButton => ({ row, col, target, color: "#000000", does: "sound" });
const t: Tablet = { on: true, rows: 2, cols: 2, buttons: [b(0, 0, "a"), b(1, 1, "z")] };
const at = (x: Tablet, row: number, col: number) => x.buttons.find((c) => c.row === row && c.col === col)?.target;

test("buttons are placed, replaced, exchanged and removed", () => {
  expect(firstFree(t)).toEqual({ row: 0, col: 1 });
  const full = put(put(t, b(0, 1, "c")), b(1, 0, "d"));
  expect(firstFree(full)).toBeNull();
  expect(put(full, b(0, 0, "new")).buttons).toHaveLength(4);
  const swapped = move(t, { row: 0, col: 0 }, { row: 1, col: 1 });
  expect([at(swapped, 0, 0), at(swapped, 1, 1)]).toEqual(["z", "a"]);
  expect(at(move(t, { row: 0, col: 0 }, { row: 1, col: 0 }), 1, 0)).toBe("a");
  expect(least(t)).toEqual({ rows: 2, cols: 2 });
  expect(least(remove(t, { row: 1, col: 1 }))).toEqual({ rows: 1, cols: 1 });
});

test("the text stays readable on any colour", () => {
  expect(COLORS.map(ink)).toEqual(COLORS.map(() => "#ffffff"));
  expect(["#ffffff", "#ffe066", "#7fffd4"].map(ink)).toEqual(Array(3).fill("#0e2424"));
});
