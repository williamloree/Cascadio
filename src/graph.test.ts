import rust from "../src-tauri/src/model.rs?raw";
import { expect, test } from "vitest";
import { EFFECTS } from "./effects";
import {
  addNode, canConnect, connect, cleaned, insertAfter, insertEffect, inputsOf, linkId, linked, pairOf, reaches, removeNodes, splitName, toggleLink,
} from "./graph";
import type { Graph } from "./types";

const empty: Graph = { nodes: [], links: [] };
const [app, out] = ["app:chrome.exe", "output:o1"];
const base = addNode(addNode(empty, "app", "chrome.exe", "Chrome"), "output", "o1", "Enceinte");

test("an app is added once, effects as often as wanted, without overlapping", () => {
  expect(addNode(base, "app", "chrome.exe", "Chrome")).toBe(base);
  const g = addNode(addNode(base, "eq", "", "EQ"), "eq", "", "EQ");
  expect(g.nodes.map((n) => n.id)).toEqual([app, out, "eq:1", "eq:2"]);
  expect(g.nodes[3].x).toBeGreaterThan(g.nodes[2].x + 320);
});

test("a first cable brings the other channel, a crossed one does not", () => {
  const g = toggleLink(base, app, out);
  expect(g.links.map((l) => [l.out, l.into])).toEqual([[0, 0], [1, 1]]);
  expect(pairOf(g, linkId(g.links[0]))).toHaveLength(2);
  expect(connect(g, g.links[0])).toBe(g);
  expect(connect(base, { from: app, to: out, out: 0, into: 1 }).links).toHaveLength(1);
  expect(toggleLink(g, app, out).links).toEqual([]);
  expect(removeNodes(g, [out]).links).toEqual([]);
});

test("an effect dropped on a cable takes its place", () => {
  const g = insertEffect(toggleLink(base, app, out), "eq", "EQ", app, out);
  expect(linked(g, app, out)).toBe(false);
  expect(reaches(g, app, out)).toBe(true);
  expect(g.links).toHaveLength(4);
  expect(g.links.every((l) => l.out === l.into)).toBe(true);
});

test("a voice changer takes everything that left the microphone", () => {
  const mic = "mic:m";
  const g = toggleLink(toggleLink(addNode(addNode(base, "mic", "m", "Micro"), "output", "o2", "Casque"), mic, out), mic, "output:o2");
  const v = insertAfter(g, "voice", "Voix", mic);
  expect(v.links.filter((l) => l.from === mic).map((l) => [l.to, l.out, l.into])).toEqual([["voice:1", 0, 0], ["voice:1", 1, 1]]);
  expect(v.links).toHaveLength(6);
  expect(reaches(v, "voice:1", out) && reaches(v, "voice:1", "output:o2")).toBe(true);
  expect(cleaned(g, mic)).toBe(mic);
  expect(cleaned(insertEffect(g, "denoise", "Anti-bruit", mic, out), mic)).toBe("denoise:1");
});

test("a switch names its inputs after the sources, even through an effect", () => {
  const two = addNode(addNode(addNode(base, "mic", "a", "Micro A"), "mic", "b", "Micro B"), "switch", "", "Sélecteur");
  const g = insertEffect(toggleLink(toggleLink(two, "mic:a", "switch:1"), "mic:b", "switch:1"), "denoise", "Anti-bruit", "mic:b", "switch:1");
  expect(inputsOf(g, "switch:1")).toEqual([{ id: "mic:a", name: "Micro A" }, { id: "denoise:1", name: "Micro B" }]);
  expect(inputsOf(two, "switch:1")).toEqual([]);
});

test("a loop or a cable in the wrong direction is refused", () => {
  const g = insertEffect(toggleLink(base, app, out), "eq", "EQ", app, out);
  const two = insertEffect(g, "gain", "G", "eq:1", out);
  expect(canConnect(two, "eq:1", "gain:1")).toBe(true);
  expect(canConnect(two, "gain:1", "eq:1")).toBe(false);
  expect(canConnect(two, out, "eq:1")).toBe(false);
  expect(canConnect(two, "eq:1", app)).toBe(false);
  expect(canConnect(two, "eq:1", "eq:1")).toBe(false);
});

test("names keep the part that tells devices apart", () => {
  expect(splitName("Haut-parleurs (Logitech (R) PRO X)")).toEqual(["Logitech (R) PRO X", "Haut-parleurs"]);
  expect(splitName("HP 25mx (NVIDIA High Definition Audio)")[0]).toBe("HP 25mx");
  expect(splitName("Haut-parleurs (High Definition Audio Device)")[0]).toBe("Haut-parleurs");
  expect(splitName("Casque")).toEqual(["Casque", ""]);
});

test("the sliders have the limits that the engine accepts", () => {
  for (const e of EFFECTS) {
    const name = e.kind[0].toUpperCase() + e.kind.slice(1);
    const arm = rust.slice(rust.indexOf(`Kind::${name}`)).split("Kind::", 2)[1];
    const found = [...arm.matchAll(/\("(\w+)", (-?[\d.]+), (-?[\d.]+), (-?[\d.]+)\)/g)];
    const expected = e.params.map((p) => [p.key, p.min, p.max, p.def]);
    expect(found.map((m) => [m[1], +m[2], +m[3], +m[4]]), e.kind).toEqual(expected);
  }
});
