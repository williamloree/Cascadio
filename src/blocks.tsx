import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import { AppWindow, Circle, Disc3, FolderOpen, Headphones, Mic, Radio, Square, Volume2, VolumeX, X, type LucideIcon } from "lucide-react";
import { createContext, useCallback, useContext } from "react";
import { run, useLive } from "./api";
import { effect, type Param } from "./effects";
import { isSink, isSource, splitName } from "./graph";
import { AppIcon, Meter, Slider, VerticalSlider, clock, pct } from "./parts";
import type { GraphNode, State } from "./types";

export type BlockNode = Node<{ node: GraphNode; streams: boolean }, "block">;

type Edit = { patch: (id: string, patch: Partial<GraphNode>, tag: string) => void; remove: (id: string) => void };
export const EditContext = createContext<Edit>({ patch: () => {}, remove: () => {} });

const TONE = { source: "text-emerald-400", sink: "text-sky-400", effect: "text-violet-400" };

function Frame(p: {
  node: GraphNode; icon: LucideIcon; label: string; wide?: boolean; children?: React.ReactNode; dim?: boolean;
}) {
  const { patch, remove } = useContext(EditContext);
  const { node } = p;
  const tone = isSource(node.kind) ? TONE.source : isSink(node.kind) ? TONE.sink : TONE.effect;
  return (
    <div className={`block-shell group rounded-2xl border border-n400 bg-n200 p-4 shadow-sm ${p.wide ? "w-80" : "w-64"}`}>
      <div className="mb-2.5 flex h-5 items-center gap-1.5 text-xs font-semibold text-ink">
        <p.icon size={14} className={tone} aria-hidden />
        <span className="flex-1 truncate">{p.label}</span>
        <button className="nodrag grid size-5 place-items-center rounded text-soft opacity-0 hover:bg-n400 hover:text-ink focus-visible:opacity-100 group-hover:opacity-100"
          aria-label={`Retirer ${p.label}`} title="Retirer du schéma" onClick={() => remove(node.id)}><X size={14} /></button>
        {!isSource(node.kind) && !isSink(node.kind) && (
          <button aria-pressed={!node.off} title={node.off ? "Remettre l'effet" : "Écouter sans l'effet"}
            onClick={() => patch(node.id, { off: !node.off }, "")}
            className={`nodrag rounded border px-1.5 font-mono text-[10px] leading-4 ${node.off
              ? "border-amber-500/50 bg-amber-500/20 text-amber-300" : "border-n500 bg-n100 text-soft hover:bg-n300"}`}>
            {node.off ? "OFF" : "ON"}
          </button>
        )}
      </div>
      <div className={`space-y-2.5 ${p.dim ? "opacity-50" : ""}`}>{p.children}</div>
      <Channels node={node} />
    </div>
  );
}

/** The two meters, each carrying the socket of its channel. */
function Channels({ node }: { node: GraphNode }) {
  const level = useCallback((s: State) => {
    if (node.kind === "app") return s.apps.find((a) => a.exe === node.key)?.level;
    if (node.kind === "mic") return s.mics.find((m) => m.id === node.key)?.level;
    if (node.kind === "output") return s.outputs.find((o) => o.id === node.key)?.level;
    return s.levels[node.id];
  }, [node.kind, node.key, node.id]);
  // A recording block has no level of its own: its sockets say enough.
  return (
    <div className="mt-3 space-y-1.5">
      {([0, 1] as const).map((c) => (
        <div key={c} className={`relative flex h-3 items-center gap-1.5 ${c ? "text-right-ch" : "text-left-ch"}`}>
          {!isSource(node.kind) && <Handle type="target" id={String(c)} position={Position.Left} className="socket" />}
          <span className="w-2 font-mono text-[10px] leading-none">{c ? "D" : "G"}</span>
          {node.kind === "record" ? <span className="h-px flex-1 bg-n400" /> : <Meter channel={c} level={level} />}
          {!isSink(node.kind) && <Handle type="source" id={String(c)} position={Position.Right} className="socket" />}
        </div>
      ))}
    </div>
  );
}

function Name({ children, detail }: { children: React.ReactNode; detail: string }) {
  return (
    <div>
      <div className="flex h-7 items-center gap-2 rounded-lg border border-n400 bg-n100 px-2 text-sm">{children}</div>
      <p className="mt-1 truncate text-[11px] text-soft" title={detail}>{detail}</p>
    </div>
  );
}

function Volume(p: { value: number; muted?: boolean; onChange: (v: number) => void; onMute?: () => void; name: string }) {
  return (
    <div className="flex items-end gap-2">
      {p.onMute && (
        <button onClick={p.onMute} aria-pressed={p.muted} aria-label={`Couper ${p.name}`} title={p.muted ? "Remettre le son" : "Couper le son"}
          className={`nodrag -ml-1 mb-px rounded p-1 hover:bg-n400 ${p.muted ? "text-amber-400" : "text-soft"}`}>
          {p.muted ? <VolumeX size={14} /> : <Volume2 size={14} />}
        </button>
      )}
      <div className="flex-1">
        <Slider label="Volume" value={p.value * 100} min={0} max={100} step={1} def={100} format={pct} onChange={(v) => p.onChange(v / 100)} />
      </div>
    </div>
  );
}

function AppBlock({ node, streams }: { node: GraphNode; streams: boolean }) {
  const { patch } = useContext(EditContext);
  const app = useLive((s) => {
    const a = s.apps.find((x) => x.exe === node.key);
    return a && { name: a.name, volume: a.volume, muted: a.muted, copied: a.copied };
  });
  const name = app?.name ?? node.name;
  const detail = !app ? "Fermée : elle sera reliée dès qu'elle jouera"
    : app.copied ? "Reste sur son ancienne sortie : copiée ici" : node.key;
  return (
    <Frame node={node} icon={AppWindow} label="Application" dim={!app}>
      <Name detail={detail}><AppIcon exe={node.key} running={!!app} size={16} /><span className="truncate">{name}</span></Name>
      {app && <Volume name={name} value={app.volume} muted={app.muted}
        onChange={(volume) => run("set_app", { exe: node.key, volume })}
        onMute={() => run("set_app", { exe: node.key, muted: !app.muted })} />}
      {streams && <Slider label="Volume dans le stream" value={(node.params.stream ?? 1) * 100} min={0} max={200} step={1} def={100}
        format={pct} onChange={(v) => patch(node.id, { params: { ...node.params, stream: v / 100 } }, `${node.id}.stream`)} />}
    </Frame>
  );
}

function MicBlock({ node }: { node: GraphNode }) {
  const { patch } = useContext(EditContext);
  const here = useLive((s) => s.mics.some((m) => m.id === node.key));
  const [device, role] = splitName(node.name);
  return (
    <Frame node={node} icon={Mic} label="Micro" dim={!here}>
      <Name detail={here ? role || "Micro" : "Débranché"}><span className="truncate" title={node.name}>{device}</span></Name>
      <Slider label="Volume" value={(node.params.volume ?? 1) * 100} min={0} max={200} step={1} def={100} format={pct}
        onChange={(v) => patch(node.id, { params: { ...node.params, volume: v / 100 } }, `${node.id}.volume`)} />
    </Frame>
  );
}

function OutputBlock({ node }: { node: GraphNode }) {
  const o = useLive((s) => {
    const x = s.outputs.find((y) => y.id === node.key);
    return x && { volume: x.volume, muted: x.muted, default: x.default, stream: x.stream };
  });
  const [device, role] = splitName(node.name);
  const detail = !o ? "Débranchée" : o.stream ? "Dans OBS : CABLE Output" : o.default ? "Sortie par défaut de Windows" : role || "Sortie";
  return (
    <Frame node={node} icon={o?.stream ? Radio : Headphones} label={o?.stream ? "Stream" : "Sortie"} dim={!o}>
      <Name detail={detail}><span className="truncate" title={node.name}>{o?.stream ? "Sortie stream" : device}</span></Name>
      {o && <Volume name={device} value={o.volume} muted={o.muted}
        onChange={(volume) => run("set_output", { id: node.key, volume })}
        onMute={() => run("set_output", { id: node.key, muted: !o.muted })} />}
    </Frame>
  );
}

function RecordBlock({ node }: { node: GraphNode }) {
  const seconds = useLive((s) => s.recording[node.id]);
  const on = seconds !== undefined;
  return (
    <Frame node={node} icon={Disc3} label="Enregistrement">
      <div className="flex gap-2">
        <button onClick={() => run("record", { id: node.id, on: !on })}
          className={`nodrag button flex-1 ${on ? "red" : ""}`}>
          {on ? <Square size={12} fill="currentColor" /> : <Circle size={12} fill="currentColor" className="text-red-400" />}
          {on ? <>Arrêter<span className="font-mono text-xs tabular-nums">{clock(seconds)}</span></> : "Enregistrer"}
        </button>
        <button onClick={() => run("open_recordings")} className="nodrag button" title="Ouvrir le dossier Musique\Patchou" aria-label="Ouvrir le dossier des enregistrements">
          <FolderOpen size={14} />
        </button>
      </div>
      <p className="text-[11px] text-soft">Fichier WAV dans Musique\Patchou</p>
    </Frame>
  );
}

const show = (p: Param) => (v: number) => {
  if (p.key === "position") return v === 0 ? "Centre" : `${Math.abs(v)} % ${v < 0 ? "G" : "D"}`;
  if (p.key === "level" && v <= p.min) return "Muet";
  return `${p.step < 1 && v % 1 ? v.toFixed(1) : Math.round(v)} ${p.unit}`;
};

function EffectBlock({ node }: { node: GraphNode }) {
  const { patch } = useContext(EditContext);
  const fx = effect(node.kind)!;
  const eq = node.kind === "eq";
  const sliders = fx.params.map((p) => {
    const props = {
      label: p.label, value: node.params[p.key] ?? p.def, min: p.min, max: p.max, step: p.step, def: p.def, format: show(p),
      onChange: (v: number) => patch(node.id, { params: { ...node.params, [p.key]: v } }, `${node.id}.${p.key}`),
    };
    return eq ? <VerticalSlider key={p.key} {...props} /> : <Slider key={p.key} {...props} />;
  });
  return (
    <Frame node={node} icon={fx.icon} label={fx.label} wide={eq} dim={node.off}>
      {eq ? <div className="flex justify-between">{sliders}</div> : sliders}
      {!fx.params.length && <p className="text-[11px] text-soft">{fx.help}</p>}
    </Frame>
  );
}

export function Block({ data: { node, streams } }: NodeProps<BlockNode>) {
  if (node.kind === "app") return <AppBlock node={node} streams={streams} />;
  if (node.kind === "mic") return <MicBlock node={node} />;
  if (node.kind === "output") return <OutputBlock node={node} />;
  if (node.kind === "record") return <RecordBlock node={node} />;
  return <EffectBlock node={node} />;
}
