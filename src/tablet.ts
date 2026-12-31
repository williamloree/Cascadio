import type { PadButton, Tablet } from "./types";

export type Place = { row: number; col: number };
export const COLORS = ["#2f6fd0", "#b23b36", "#2f7d4f", "#7a4fc0", "#95600f", "#b03f7c", "#1f7a80", "#46586b"];

const is = (a: Place) => (b: Place) => a.row === b.row && a.col === b.col;

export function firstFree(t: Tablet): Place | null {
  for (let row = 0; row < t.rows; row++) for (let col = 0; col < t.cols; col++) {
    if (!t.buttons.some(is({ row, col }))) return { row, col };
  }
  return null;
}

/** Takes the place of the button already there. */
export const put = (t: Tablet, b: PadButton): Tablet => ({ ...t, buttons: [...t.buttons.filter((x) => !is(b)(x)), b] });

export const remove = (t: Tablet, at: Place): Tablet => ({ ...t, buttons: t.buttons.filter((b) => !is(at)(b)) });

/** Two buttons exchange their places. */
export const move = (t: Tablet, from: Place, to: Place): Tablet => ({
  ...t, buttons: t.buttons.map((b) => (is(from)(b) ? { ...b, ...to } : is(to)(b) ? { ...b, ...from } : b)),
});

/** The smallest grid that keeps every button. */
export const least = (t: Tablet) => ({
  rows: Math.max(1, ...t.buttons.map((b) => b.row + 1)), cols: Math.max(1, ...t.buttons.map((b) => b.col + 1)),
});
