import {
  Background, BackgroundVariant, Controls, ReactFlow, ReactFlowProvider, applyNodeChanges, useReactFlow,
  type Connection, type Edge, type EdgeChange, type NodeChange,
} from "@xyflow/react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getLive, useLive, usePatchou, useProblem } from "./api";
import { Block, EditContext, type BlockNode } from "./blocks";
import { CableDialog } from "./CableDialog";
import { effect } from "./effects";
import { addNode, canConnect, connect, insertEffect, linkId, pairOf, patchNode, reaches, removeNodes } from "./graph";
import { DRAG, Palette, type Item } from "./Palette";
import { Problem } from "./parts";
import { TopBar } from "./TopBar";
import type { Graph, GraphNode } from "./types";

const nodeTypes = { block: Block };
type View = Record<string, { x: number; y: number; selected?: boolean; width?: number; height?: number }>;
const typing = (t: EventTarget | null) => t instanceof HTMLInputElement && t.type !== "range";

export function Main() {
  const patchou = usePatchou();
  const problem = useProblem();
  const dialog = useRef<HTMLDialogElement>(null);
  const { settings, setGraph, undo, redo } = patchou;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || typing(e.target)) return;
      const key = e.key.toLowerCase();
      if (key === "z" || key === "y") {
        e.preventDefault();
        (key === "y" || e.shiftKey ? redo : undo)?.();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [undo, redo]);

  if (!settings) return problem ? <Problem text={problem} /> : null;
  return (
    <div className="flex h-full flex-col">
      <TopBar {...patchou} settings={settings} />
      {problem && <Problem text={problem} />}
      <ReactFlowProvider key={settings.profile}>
        <Editor graph={settings.graph} setGraph={setGraph} enabled={settings.enabled} onCable={() => dialog.current?.showModal()} />
      </ReactFlowProvider>
      <CableDialog ref={dialog} />
    </div>
  );
}

function Editor({ graph, setGraph, enabled, onCable }: {
  graph: Graph; setGraph: (g: Graph, tag?: string) => void; enabled: boolean; onCable: () => void;
}) {
  // What React Flow handles live (dragging, selection, sizes); positions are saved on drop.
  const [view, setView] = useState<View>({});
  const [selected, setSelected] = useState<string[]>([]);
  const flow = useReactFlow();
  const stream = useLive((s) => s.outputs.find((o) => o.stream)?.id);
  const sounding = useLive((s) => [
    ...s.apps.filter((a) => a.level[0] + a.level[1] > 0.001).map((a) => `app:${a.exe}`),
    ...s.mics.filter((m) => m.level[0] + m.level[1] > 0.001).map((m) => `mic:${m.id}`),
    ...Object.entries(s.levels).filter(([, l]) => l[0] + l[1] > 0.001).map(([id]) => id),
  ]);

  const nodes = useMemo<BlockNode[]>(() => graph.nodes.map((n) => {
    const v = view[n.id];
    const streams = n.kind === "app" && graph.nodes.some((o) => o.kind === "output" && o.key === stream && reaches(graph, n.id, o.id));
    return {
      id: n.id, type: "block", position: { x: v?.x ?? n.x, y: v?.y ?? n.y }, selected: v?.selected,
      measured: v?.width ? { width: v.width, height: v.height } : undefined, data: { node: n, streams },
    };
  }), [graph, view, stream]);

  const edges = useMemo<Edge[]>(() => graph.links.map((l) => {
    const id = linkId(l);
    return {
      id, source: l.from, target: l.to, sourceHandle: String(l.out), targetHandle: String(l.into),
      selected: selected.includes(id), className: `${l.out ? "right" : "left"} ${enabled && sounding.includes(l.from) ? "sounding" : ""}`,
      style: { opacity: enabled ? 1 : 0.4 },
    };
  }), [graph, selected, enabled, sounding]);

  const edit = useMemo(() => ({
    patch: (id: string, patch: Partial<GraphNode>, tag: string) => setGraph(patchNode(graph, id, patch), tag),
    remove: (id: string) => setGraph(removeNodes(graph, [id])),
  }), [graph, setGraph]);

  const onNodesChange = (changes: NodeChange<BlockNode>[]) => {
    const next = applyNodeChanges(changes.filter((c) => c.type !== "remove"), nodes);
    setView(Object.fromEntries(next.map((n) => [n.id, {
      ...n.position, selected: n.selected, width: n.measured?.width, height: n.measured?.height,
    }])));
  };
  const onEdgesChange = (changes: EdgeChange[]) => {
    const off = changes.flatMap((c) => (c.type === "select" && !c.selected ? [c.id] : []));
    const on = changes.flatMap((c) => (c.type === "select" && c.selected ? [c.id] : []));
    if (on.length + off.length) setSelected((s) => [...new Set([...s.filter((i) => !off.includes(i)), ...on])]);
  };
  // One callback for both, so that deleting a block and a cable together saves once.
  const drop = (cables: string[], blocks: string[] = []) => {
    setGraph(removeNodes({ ...graph, links: graph.links.filter((l) => !cables.includes(linkId(l))) }, blocks));
    setSelected([]);
  };
  const savePositions = (_: unknown, __: BlockNode, moved: BlockNode[]) => setGraph({
    ...graph,
    nodes: graph.nodes.map((n) => {
      const m = moved.find((b) => b.id === n.id);
      return m ? { ...n, x: m.position.x, y: m.position.y } : n;
    }),
  });
  const onConnect = (c: Connection) =>
    setGraph(connect(graph, { from: c.source, to: c.target, out: Number(c.sourceHandle), into: Number(c.targetHandle) }));

  const add = useCallback((i: Item, at?: { x: number; y: number }, cable?: string) => {
    const l = effect(i.kind) && graph.links.find((x) => linkId(x) === cable);
    if (l) return setGraph(insertEffect(graph, i.kind, i.name, l.from, l.to));
    setGraph(addNode(graph, i.kind, i.key, i.name, at));
    if (!at) requestAnimationFrame(() => void flow.fitView({ duration: 200, maxZoom: 1 }));
  }, [graph, setGraph, flow]);

  const onDrop = (e: React.DragEvent) => {
    const data = e.dataTransfer.getData(DRAG);
    if (!data) return;
    e.preventDefault();
    const under = document.elementFromPoint(e.clientX, e.clientY)?.closest(".react-flow__edge");
    const p = flow.screenToFlowPosition({ x: e.clientX, y: e.clientY });
    add(JSON.parse(data) as Item, { x: p.x - 128, y: p.y - 24 }, under?.getAttribute("data-id") ?? undefined);
  };
  const addAll = () => {
    const s = getLive();
    const g = s.apps.reduce((h, a) => addNode(h, "app", a.exe, a.name), graph);
    setGraph(s.outputs.reduce((h, o) => addNode(h, "output", o.id, o.name), g));
    requestAnimationFrame(() => void flow.fitView({ maxZoom: 1 }));
  };

  return (
    <EditContext value={edit}>
      <div className="flex min-h-0 flex-1">
        <main className="relative min-w-0 flex-1" onDrop={onDrop}
          onDragOver={(e) => { e.preventDefault(); e.dataTransfer.dropEffect = "move"; }}>
          <ReactFlow<BlockNode> nodes={nodes} edges={edges} nodeTypes={nodeTypes} colorMode="dark" fitView
            fitViewOptions={{ maxZoom: 1 }} minZoom={0.3} maxZoom={1.75} deleteKeyCode={["Delete", "Backspace"]}
            proOptions={{ hideAttribution: true }} connectionRadius={24}
            onNodesChange={onNodesChange} onEdgesChange={onEdgesChange} onConnect={onConnect} onNodeDragStop={savePositions}
            isValidConnection={(c) => canConnect(graph, c.source, c.target)}
            onEdgeClick={(e, edge) => setSelected(e.altKey ? [edge.id] : pairOf(graph, edge.id))}
            onDelete={(gone) => drop(gone.edges.map((e) => e.id), gone.nodes.map((n) => n.id))}>
            <Background variant={BackgroundVariant.Dots} gap={20} size={1.5} color="var(--color-n400)" />
            <Controls showInteractive={false} />
          </ReactFlow>
          {graph.nodes.length === 0 && (
            <div className="pointer-events-none absolute inset-0 grid place-items-center">
              <div className="max-w-sm space-y-4 text-center">
                <p className="text-lg font-semibold">Quelle application, sur quelle sortie ?</p>
                <p className="text-sm text-soft">Place tes applications et tes sorties, puis tire un câble de l'une à l'autre.</p>
                <button onClick={addAll} className="button green pointer-events-auto mx-auto">Placer tout ce qui est détecté</button>
              </div>
            </div>
          )}
          {selected.length > 0 && (
            <div className="absolute bottom-4 left-1/2 flex -translate-x-1/2 items-center gap-3 rounded-full border border-n400 bg-n100 py-1 pl-4 pr-1 text-xs text-soft shadow-sm">
              {selected.length > 1 ? "Câble choisi. Alt + clic pour un seul canal." : "Un seul canal choisi."}
              <button className="button red" onClick={() => drop(selected)}>Retirer</button>
            </div>
          )}
        </main>
        <Palette graph={graph} onAdd={(i) => add(i, undefined, selected[0])} onCable={onCable} />
      </div>
    </EditContext>
  );
}
