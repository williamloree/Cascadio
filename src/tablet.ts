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

/** On the tablet a tap moves the slider at once: no more than a small boost there. */
export const LEVEL = { min: -60, max: 6 };
/** Volume of a device of Windows. */
export const PERCENT = { min: 0, max: 100 };
export const levelText = (v: number) => (v <= LEVEL.min ? "Muet" : `${v > 0 ? "+" : ""}${Math.round(v)} dB`);

/** White or dark, whichever is easier to read on this colour. */
export function ink(color: string): string {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16) / 255)
    .map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.19 ? "#0e2424" : "#ffffff";
}

/** The smallest grid that keeps every button. */
export const least = (t: Tablet) => ({
  rows: Math.max(1, ...t.buttons.map((b) => b.row + 1)), cols: Math.max(1, ...t.buttons.map((b) => b.col + 1)),
});
