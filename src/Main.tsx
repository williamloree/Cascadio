import {
  ReactFlow, ReactFlowProvider, applyNodeChanges, useReactFlow,
  type Connection, type Edge, type EdgeChange, type NodeChange,
} from "@xyflow/react";
import { Maximize, Redo2, Undo2, ZoomIn, ZoomOut } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getLive, useLive, useCascadio, useProblem } from "./api";
import { Block, Cable, EditContext, type BlockNode } from "./blocks";
import { CableDialog } from "./CableDialog";
import { DevicesDialog } from "./DevicesDialog";
import { effect } from "./effects";
import { addNode, canConnect, connect, inputsOf, insertEffect, linkId, pairOf, patchNode, reaches, removeNodes } from "./graph";
import { Problem } from "./parts";
import { DRAG, Effects, Outputs, Sources, type Item } from "./Shelves";
import { ShortcutsDialog } from "./ShortcutsDialog";
import { SoundPanel } from "./SoundPanel";
import { TabletPage } from "./TabletPage";
import { TabsDialog } from "./TabsDialog";
import { TopBar, type Panel } from "./TopBar";
import { VoicePanel } from "./VoicePanel";
import type { GraphNode, Settings } from "./types";

const nodeTypes = { block: Block };
const edgeTypes = { cable: Cable };
type View = Record<string, { x: number; y: number; selected?: boolean; width?: number; height?: number }>;
const typing = (t: EventTarget | null) => t instanceof HTMLInputElement && t.type !== "range";

export function Main() {
  const cascadio = useCascadio();
  const problem = useProblem();
  const dialog = useRef<HTMLDialogElement>(null);
  const devices = useRef<HTMLDialogElement>(null);
  const keys = useRef<HTMLDialogElement>(null);
  const tabs = useRef<HTMLDialogElement>(null);
  const { settings, undo, redo } = cascadio;
  const [panel, setPanel] = useState<Panel>("");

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
      <TopBar {...cascadio} settings={settings} panel={panel} setPanel={setPanel} onKeys={() => keys.current?.showModal()} />
      {problem && <Problem text={problem} />}
      {panel === "tablet" ? <TabletPage settings={settings} /> : (
        <ReactFlowProvider key={settings.profile}>
          <Editor {...cascadio} settings={settings} panel={panel} onCable={() => dialog.current?.showModal()}
            onDevices={() => devices.current?.showModal()} onTabs={() => tabs.current?.showModal()} />
        </ReactFlowProvider>
      )}
      <DevicesDialog ref={devices} />
      <CableDialog ref={dialog} />
      <TabsDialog ref={tabs} on={settings.tabs} />
      <ShortcutsDialog ref={keys} settings={settings} />
    </div>
  );
}

type EditorProps = Pick<ReturnType<typeof useCascadio>, "setGraph" | "undo" | "redo" | "savedAt">
  & { settings: Settings; panel: Panel; onCable: () => void; onDevices: () => void; onTabs: () => void };

function Editor({ settings, setGraph, undo, redo, savedAt, panel, onCable, onDevices, onTabs }: EditorProps) {
  const { graph, enabled } = settings;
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
      id, type: "cable", source: l.from, target: l.to, sourceHandle: String(l.out), targetHandle: String(l.into),
      selected: selected.includes(id), className: `${l.out ? "right" : "left"} ${enabled && sounding.includes(l.from) ? "sounding" : ""}`,
    };
  }), [graph, selected, enabled, sounding]);

  const edit = useMemo(() => ({
    patch: (id: string, patch: Partial<GraphNode>, tag: string) => setGraph(patchNode(graph, id, patch), tag),
    remove: (id: string) => setGraph(removeNodes(graph, [id])),
    inputs: (id: string) => inputsOf(graph, id),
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
    add(JSON.parse(data) as Item, { x: p.x - 120, y: p.y - 24 }, under?.getAttribute("data-id") ?? undefined);
  };
  const addAll = () => {
    const s = getLive();
    const g = s.apps.reduce((h, a) => addNode(h, "app", a.exe, a.name), graph);
    setGraph(s.outputs.reduce((h, o) => addNode(h, "output", o.id, o.name), g));
    requestAnimationFrame(() => void flow.fitView({ maxZoom: 1 }));
  };

  const pick = (i: Item, placed?: string) => {
    if (placed) void flow.fitView({ nodes: [{ id: placed }], duration: 250, maxZoom: 1 });
    else add(i, undefined, selected[0]);
  };

  return (
    <EditContext value={edit}>
      <Sources graph={graph} onPick={pick} onTabs={onTabs} />
      <div className="flex min-h-0 flex-1">
        <Effects graph={graph} onPick={pick} />
        <main className="relative min-w-0 flex-1 overflow-hidden rounded-l-xl" onDrop={onDrop}
          onDragOver={(e) => { e.preventDefault(); e.dataTransfer.dropEffect = "move"; }}>
          <ReactFlow<BlockNode> nodes={nodes} edges={edges} nodeTypes={nodeTypes} edgeTypes={edgeTypes} colorMode="dark" fitView
            fitViewOptions={{ maxZoom: 1, padding: 0.15 }} minZoom={0.3} maxZoom={1.75} deleteKeyCode={["Delete", "Backspace"]}
            proOptions={{ hideAttribution: true }} connectionRadius={28}
            onNodesChange={onNodesChange} onEdgesChange={onEdgesChange} onConnect={onConnect} onNodeDragStop={savePositions}
            isValidConnection={(c) => canConnect(graph, c.source, c.target)}
            onEdgeClick={(e, edge) => setSelected(e.altKey ? [edge.id] : pairOf(graph, edge.id))}
            onDelete={(gone) => drop(gone.edges.map((e) => e.id), gone.nodes.map((n) => n.id))} />
          {graph.nodes.length === 0 && (
            <div className="pointer-events-none absolute inset-0 grid place-items-center">
              <div className="max-w-md space-y-4 text-center">
                <p className="text-2xl">Le son descend.</p>
                <p className="text-mute">Prends une application en haut, une sortie en bas, et tire un câble de l'une à l'autre.
                  Un effet se pose sur le câble.</p>
                <button onClick={addAll} className="button main pointer-events-auto mx-auto">Placer tout ce qui est détecté</button>
              </div>
            </div>
          )}
          {selected.length > 0 && (
            <div className="absolute left-1/2 top-3 flex -translate-x-1/2 items-center gap-3 rounded-lg bg-enamel py-1.5 pl-4 pr-1.5 text-sm text-coal shadow-lg">
              {selected.length > 1 ? "Gauche et droite. Alt + clic pour un seul câble." : "Un seul câble choisi."}
              <button className="button" onClick={() => drop(selected)}>Débrancher</button>
            </div>
          )}
          <div className="absolute bottom-3 right-3 flex items-center rounded-lg bg-well p-1">
            {savedAt > 0 && <span className="px-2 text-xs text-mute">Enregistré</span>}
            <button className="icon-button" title="Annuler (Ctrl+Z)" aria-label="Annuler" disabled={!undo} onClick={() => undo?.()}><Undo2 size={16} /></button>
            <button className="icon-button" title="Rétablir (Ctrl+Y)" aria-label="Rétablir" disabled={!redo} onClick={() => redo?.()}><Redo2 size={16} /></button>
            <button className="icon-button" title="Reculer" aria-label="Reculer" onClick={() => flow.zoomOut()}><ZoomOut size={16} /></button>
            <button className="icon-button" title="Tout voir" aria-label="Tout voir" onClick={() => flow.fitView({ maxZoom: 1 })}><Maximize size={15} /></button>
            <button className="icon-button" title="Approcher" aria-label="Approcher" onClick={() => flow.zoomIn()}><ZoomIn size={16} /></button>
          </div>
        </main>
        {panel === "sounds" && <SoundPanel settings={settings} graph={graph} onPick={pick} />}
        {panel === "voice" && <VoicePanel settings={settings} graph={graph} setGraph={setGraph} />}
      </div>
      <Outputs graph={graph} onPick={pick} onCable={onCable} onDevices={onDevices} />
    </EditContext>
  );
}
