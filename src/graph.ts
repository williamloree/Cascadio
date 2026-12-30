import type { Graph, GraphNode, Kind } from "./types";

export const LINES = ["#f5b82e", "#3fa7d6", "#5fbf77", "#ee6352", "#b185db", "#f49ac1", "#59cdc1"];
export const STREAM = "#ee6352";

export const nodeId = (kind: Kind, key: string) => `${kind}:${key}`;

const ROLE = /^(haut-parleurs|casque|écouteurs|microphone|réseau de microphones|speakers|headphones|headset|headset microphone)$/i;
const CHIP = /high definition audio|realtek/i;

/**
 * Title then detail, keeping the part that tells two devices apart:
 * "Haut-parleurs (Logitech PRO X)" is a "Logitech PRO X", "HP 25mx (NVIDIA…)" is an "HP 25mx".
 */
export function splitName(name: string): [string, string] {
  const m = /^(.*?) \((.*)\)$/.exec(name);
  if (!m) return [name, ""];
  return ROLE.test(m[1]) && !CHIP.test(m[2]) ? [m[2], m[1]] : [m[1], m[2]];
}

export function addNode(g: Graph, kind: Kind, key: string, name: string): Graph {
  const id = nodeId(kind, key);
  if (g.nodes.some((n) => n.id === id)) return g;
  const output = kind === "output";
  const column = g.nodes.filter((n) => (n.kind === "output") === output);
  const y = column.length ? Math.max(...column.map((n) => n.y)) + 130 : 40;
  const node: GraphNode = { id, kind, key, name, x: output ? 560 : 40, y, gain: 1 };
  return { ...g, nodes: [...g.nodes, node] };
}

export function removeNodes(g: Graph, ids: string[]): Graph {
  return {
    nodes: g.nodes.filter((n) => !ids.includes(n.id)),
    links: g.links.filter((l) => !ids.includes(l.from) && !ids.includes(l.to)),
  };
}

export function toggleLink(g: Graph, from: string, to: string): Graph {
  const has = g.links.some((l) => l.from === from && l.to === to);
  return {
    ...g,
    links: has ? g.links.filter((l) => l.from !== from || l.to !== to) : [...g.links, { from, to }],
  };
}

export const linked = (g: Graph, from: string, to: string) =>
  g.links.some((l) => l.from === from && l.to === to);

/** A color stays with its output as long as the output keeps its place on the map. */
export function lineColor(g: Graph, outputKey: string, stream: boolean): string {
  if (stream) return STREAM;
  const free = LINES.filter((c) => c !== STREAM);
  const i = g.nodes.filter((n) => n.kind === "output").findIndex((n) => n.key === outputKey);
  return i < 0 ? "#a3acba" : free[i % free.length];
}
