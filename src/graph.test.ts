import { expect, test } from "vitest";
import { addNode, lineColor, linked, nodeId, removeNodes, splitName, toggleLink } from "./graph";
import type { Graph } from "./types";

const empty: Graph = { nodes: [], links: [] };
const app = nodeId("app", "chrome.exe");
const out = nodeId("output", "o1");
const base = addNode(addNode(empty, "app", "chrome.exe", "Chrome"), "output", "o1", "Enceinte");

test("adding twice keeps one block, and blocks do not overlap", () => {
  expect(addNode(base, "app", "chrome.exe", "Chrome")).toBe(base);
  const more = addNode(base, "app", "game.exe", "Jeu");
  expect(more.nodes[2].y).toBeGreaterThan(more.nodes[0].y);
});

test("a link toggles, and leaves with its block", () => {
  const g = toggleLink(base, app, out);
  expect(linked(g, app, out)).toBe(true);
  expect(toggleLink(g, app, out).links).toEqual([]);
  expect(removeNodes(g, [out])).toEqual({ nodes: [g.nodes[0]], links: [] });
});

test("names and colors", () => {
  expect(splitName("Haut-parleurs (Logitech (R) PRO X)")).toEqual(["Logitech (R) PRO X", "Haut-parleurs"]);
  expect(splitName("HP 25mx (NVIDIA High Definition Audio)")[0]).toBe("HP 25mx");
  expect(splitName("Haut-parleurs (High Definition Audio Device)")[0]).toBe("Haut-parleurs");
  expect(splitName("Casque")).toEqual(["Casque", ""]);
  const two = addNode(base, "output", "o2", "Casque");
  expect(lineColor(two, "o1", false)).not.toBe(lineColor(two, "o2", false));
});
