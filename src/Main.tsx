import {
  Background, Controls, ReactFlow, applyNodeChanges,
  type Connection, type Edge, type EdgeChange, type NodeChange,
} from "@xyflow/react";
import { Pause, Play, Plus, Radio } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { call, useAiguillage } from "./api";
import { Block, type BlockNode } from "./blocks";
import { CableDialog } from "./CableDialog";
import { addNode, lineColor, linked, nodeId, removeNodes, splitName, toggleLink } from "./graph";
import { AppIcon, Problem } from "./parts";
import type { Graph, Kind } from "./types";

const nodeTypes = { block: Block };
type View = Record<string, { x: number; y: number; selected?: boolean; width?: number; height?: number }>;
type Item = { key: string; name: string };

export function Main() {
  const { state, settings, setGraph, setEnabled, run, error } = useAiguillage();
  // What React Flow handles live (dragging, selection, sizes); positions are saved on drop.
  const [view, setView] = useState<View>({});
  const [selected, setSelected] = useState<string[]>([]);
  const dialog = useRef<HTMLDialogElement>(null);

  const graph = settings?.graph;
  const onGain = useCallback((id: string, gain: number) => {
    if (graph) setGraph({ ...graph, nodes: graph.nodes.map((n) => (n.id === id ? { ...n, gain } : n)) });
  }, [graph, setGraph]);

  const nodes = useMemo<BlockNode[]>(() => (graph?.nodes ?? []).map((n) => {
    const output = state.outputs.find((o) => n.kind === "output" && o.id === n.key);
    const v = view[n.id];
    return {
      id: n.id, type: "block", position: { x: v?.x ?? n.x, y: v?.y ?? n.y }, selected: v?.selected,
      measured: v?.width ? { width: v.width, height: v.height } : undefined,
      data: {
        node: n, run, onGain, output,
        color: graph && n.kind === "output" ? lineColor(graph, n.key, !!output?.stream) : "",
        app: state.apps.find((a) => n.kind === "app" && a.exe === n.key),
        mic: state.mics.find((m) => n.kind === "mic" && m.id === n.key),
      },
    };
  }), [graph, state, view, run, onGain]);

  if (!settings || !graph) return error ? <Problem text={error} /> : null;
  const { enabled } = settings;

  const edges: Edge[] = graph.links.map((l) => {
    const target = nodes.find((n) => n.id === l.to);
    const id = `${l.from}>${l.to}`;
    return {
      id, source: l.from, target: l.to, selected: selected.includes(id),
      style: { stroke: target?.data.color, opacity: enabled && target?.data.output ? 1 : 0.35 },
    };
  });

  const onNodesChange = (changes: NodeChange<BlockNode>[]) => {
    const next = applyNodeChanges(changes.filter((c) => c.type !== "remove"), nodes);
    setView(Object.fromEntries(next.map((n) => [n.id, {
      ...n.position, selected: n.selected, width: n.measured?.width, height: n.measured?.height,
    }])));
  };
  const onEdgesChange = (changes: EdgeChange[]) => {
    for (const c of changes) {
      if (c.type === "select") setSelected((s) => (c.selected ? [...s, c.id] : s.filter((i) => i !== c.id)));
    }
  };
  // One callback for both, so that deleting a block and a line together saves once.
  const onDelete = (gone: { nodes: BlockNode[]; edges: Edge[] }) => {
    const ids = gone.edges.map((e) => e.id);
    const links = graph.links.filter((l) => !ids.includes(`${l.from}>${l.to}`));
    setGraph(removeNodes({ ...graph, links }, gone.nodes.map((n) => n.id)));
  };
  const savePositions = (_: unknown, __: BlockNode, moved: BlockNode[]) => setGraph({
    ...graph,
    nodes: graph.nodes.map((n) => {
      const m = moved.find((b) => b.id === n.id);
      return m ? { ...n, x: m.position.x, y: m.position.y } : n;
    }),
  });
  const connect = (c: Connection) => {
    if (!linked(graph, c.source, c.target)) setGraph(toggleLink(graph, c.source, c.target));
  };

  const lists: [string, Kind, Item[]][] = [
    ["Applications", "app", state.apps.map((a) => ({ key: a.exe, name: a.name }))],
    ["Micros", "mic", state.mics.map((m) => ({ key: m.id, name: m.name }))],
    ["Sorties", "output", state.outputs.map((o) => ({ key: o.id, name: o.name }))],
  ];
  const addAll = () => setGraph(lists
    .filter(([, kind]) => kind !== "mic")
    .reduce<Graph>((g, [, kind, items]) => items.reduce((h, i) => addNode(h, kind, i.key, i.name), g), graph));

  return (
    <div className="flex h-full">
      <aside className="flex w-64 shrink-0 flex-col overflow-y-auto bg-panel p-4">
        <h1 className="mb-4 text-xl font-semibold">Aiguillage</h1>
        <button onClick={() => setEnabled(!enabled)}
          className={`mb-5 flex items-center justify-center gap-2 rounded-lg px-3 py-2 font-medium ${enabled ? "bg-raised hover:bg-edge" : "bg-warn text-ground"}`}>
          {enabled ? <Pause size={16} /> : <Play size={16} />}
          {enabled ? "Mettre en pause" : "En pause : reprendre"}
        </button>
        {lists.map(([title, kind, items]) => {
          const rest = items.filter((i) => !graph.nodes.some((n) => n.id === nodeId(kind, i.key)));
          return (
            <section key={kind} className="mb-4">
              <h2 className="mb-1 text-sm font-medium text-soft">{title}</h2>
              {rest.map((i) => (
                <button key={i.key} title={i.name} onClick={() => setGraph(addNode(graph, kind, i.key, i.name))}
                  className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left hover:bg-raised">
                  {kind === "app" && <AppIcon exe={i.key} running size={18} />}
                  <span className="min-w-0 flex-1 truncate">{kind === "app" ? i.name : splitName(i.name)[0]}</span>
                  <Plus size={16} className="text-soft" aria-label="Ajouter au schéma" />
                </button>
              ))}
              {rest.length === 0 && (
                <p className="px-2 text-xs text-soft">{items.length ? "Tout est sur le schéma." : "Rien pour l'instant."}</p>
              )}
            </section>
          );
        })}
        <div className="mt-auto space-y-3 pt-4">
          {!state.outputs.some((o) => o.stream) && (
            <button onClick={() => dialog.current?.showModal()}
              className="flex w-full items-center justify-center gap-2 rounded-lg bg-ink px-3 py-2 font-medium text-ground hover:bg-white">
              <Radio size={16} />Créer la sortie stream
            </button>
          )}
          <Autostart />
        </div>
      </aside>

      <main className="flex min-w-0 flex-1 flex-col">
        {error && <Problem text={error} />}
        <div className="relative flex-1">
          <ReactFlow<BlockNode> nodes={nodes} edges={edges} nodeTypes={nodeTypes} colorMode="dark" fitView
            fitViewOptions={{ maxZoom: 1 }} minZoom={0.4} maxZoom={1.5} deleteKeyCode={["Delete", "Backspace"]}
            onNodesChange={onNodesChange} onEdgesChange={onEdgesChange} onDelete={onDelete} onConnect={connect}
            onNodeDragStop={savePositions}>
            <Background gap={28} size={2} color="#262c35" />
            <Controls showInteractive={false} />
          </ReactFlow>
          {graph.nodes.length === 0 && (
            <div className="absolute inset-0 grid place-items-center">
              <div className="max-w-sm space-y-4 text-center">
                <p className="text-lg font-semibold">Quelle application, sur quelle sortie ?</p>
                <p className="text-soft">Place tes applications et tes sorties, puis tire une ligne de l'une à l'autre.</p>
                <button onClick={addAll} className="rounded-lg bg-ink px-4 py-2 font-medium text-ground hover:bg-white">
                  Placer tout ce qui est détecté
                </button>
              </div>
            </div>
          )}
        </div>
        <p className="border-t border-edge px-4 py-2 text-xs text-soft">
          Tire un rond vers un autre pour relier. Clique une ligne ou un bloc, puis Suppr, pour l'enlever.
        </p>
      </main>
      <CableDialog ref={dialog} />
    </div>
  );
}

function Autostart() {
  const [on, setOn] = useState(false);
  useEffect(() => { void call<boolean>("get_autostart").then((v) => setOn(!!v)); }, []);
  return (
    <label className="flex cursor-pointer items-center gap-2 text-sm">
      <input type="checkbox" checked={on} className="size-4 accent-ink"
        onChange={(e) => { const v = e.target.checked; call("set_autostart", { on: v }).then(() => setOn(v), () => {}); }} />
      Lancer avec Windows
    </label>
  );
}
