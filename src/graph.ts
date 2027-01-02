import type { Graph, GraphNode, Kind, Link } from "./types";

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

export const isSource = (k: Kind) => k === "app" || k === "mic" || k === "sounds" || k === "cast" || k === "tab";
export const isSink = (k: Kind) => k === "output" || k === "record";
const isDevice = (k: Kind) => isSource(k) || k === "output";

/** Apps and devices are unique, effects are not. */
export function newId(g: Graph, kind: Kind, key: string): string {
  if (isDevice(kind)) return `${kind}:${key}`;
  let i = 1;
  while (g.nodes.some((n) => n.id === `${kind}:${i}`)) i++;
  return `${kind}:${i}`;
}

/** The sound goes down: sources, then effects, then outputs. */
const ROW = (k: Kind) => (isSource(k) ? 0 : isSink(k) ? 600 : 260);

export function addNode(
  g: Graph, kind: Kind, key: string, name: string, at?: { x: number; y: number },
): Graph {
  const id = newId(g, kind, key);
  if (g.nodes.some((n) => n.id === id)) return g;
  const row = g.nodes.filter((n) => Math.abs(n.y - ROW(kind)) < 150);
  const x = row.length ? Math.max(...row.map((n) => n.x)) + (row.some((n) => n.kind === "eq") ? 350 : 280) : 0;
  const node: GraphNode = { id, kind, key, name, params: {}, off: false, ...(at ?? { x, y: ROW(kind) }) };
  return { ...g, nodes: [...g.nodes, node] };
}

/** Puts a new effect in the middle of the cables that join two blocks. */
export function insertEffect(g: Graph, kind: Kind, name: string, from: string, to: string): Graph {
  const [a, b] = [from, to].map((id) => g.nodes.find((n) => n.id === id)!);
  const id = newId(g, kind, "");
  const next = addNode(g, kind, "", name, { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });
  return {
    ...next,
    links: g.links.flatMap((l) => (l.from === from && l.to === to
      ? [{ ...l, to: id, into: l.out }, { ...l, from: id }]
      : [l])),
  };
}

/** Puts a new effect right after a block: everything the block fed is now fed by the effect. */
export function insertAfter(g: Graph, kind: Kind, name: string, from: string): Graph {
  const to = newId(g, kind, "");
  const links = g.links.map((l) => (l.from === from ? { ...l, from: to } : l));
  return connect({ ...addNode(g, kind, "", name), links }, { from, to, out: 0, into: 0 });
}

/** The last cleaning effect after a microphone: they only recognise a voice that is not changed yet. */
export function cleaned(g: Graph, from: string): string {
  const next = g.links.map((l) => (l.from === from ? g.nodes.find((n) => n.id === l.to) : undefined))
    .find((n) => n?.kind === "denoise" || n?.kind === "gate");
  return next ? cleaned(g, next.id) : from;
}

export function removeNodes(g: Graph, ids: string[]): Graph {
  return {
    nodes: g.nodes.filter((n) => !ids.includes(n.id)),
    links: g.links.filter((l) => !ids.includes(l.from) && !ids.includes(l.to)),
  };
}

export const linkId = (l: Link) => `${l.from}>${l.to}>${l.out}${l.into}`;

/** The two straight cables of a stereo pair go together. */
export function pairOf(g: Graph, id: string): string[] {
  const l = g.links.find((x) => linkId(x) === id);
  if (!l || l.out !== l.into) return [id];
  return g.links.filter((x) => x.from === l.from && x.to === l.to && x.out === x.into).map(linkId);
}

/** The first cable drawn left to left (or right to right) brings the other one with it. */
export function connect(g: Graph, l: Link): Graph {
  if (g.links.some((x) => linkId(x) === linkId(l))) return g;
  const first = !g.links.some((x) => x.from === l.from && x.to === l.to);
  const added = first && l.out === l.into ? [0, 1].map((c) => ({ ...l, out: c, into: c })) : [l];
  return { ...g, links: [...g.links, ...added] };
}

export const linked = (g: Graph, from: string, to: string) =>
  g.links.some((l) => l.from === from && l.to === to);

export function toggleLink(g: Graph, from: string, to: string): Graph {
  return linked(g, from, to)
    ? { ...g, links: g.links.filter((l) => l.from !== from || l.to !== to) }
    : connect(g, { from, to, out: 0, into: 0 });
}

/** Whether the sound of `from` arrives in `to`, effects included. */
export function reaches(g: Graph, from: string, to: string): boolean {
  const seen = new Set([from]);
  // A set visits what is added to it on the way.
  for (const id of seen) for (const l of g.links) if (l.from === id) seen.add(l.to);
  return from !== to && seen.has(to);
}

/** What enters a block, named after where the sound comes from. */
export function inputsOf(g: Graph, id: string): { id: string; name: string }[] {
  const into = [...new Set(g.links.filter((l) => l.to === id).map((l) => l.from))];
  return into.map((from) => {
    const sources = g.nodes.filter((n) => isSource(n.kind) && (n.id === from || reaches(g, n.id, from)));
    const names = sources.length ? sources : g.nodes.filter((n) => n.id === from);
    return { id: from, name: names.map((n) => splitName(n.name)[0]).join(" + ") };
  });
}

export function canConnect(g: Graph, from: string, to: string): boolean {
  const kind = (id: string) => g.nodes.find((n) => n.id === id)?.kind;
  const [a, b] = [kind(from), kind(to)];
  return !!a && !!b && !isSink(a) && !isSource(b) && from !== to && !reaches(g, to, from);
}

export const patchNode = (g: Graph, id: string, patch: Partial<GraphNode>): Graph =>
  ({ ...g, nodes: g.nodes.map((n) => (n.id === id ? { ...n, ...patch } : n)) });
