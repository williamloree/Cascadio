import { BaseEdge, Handle, Position, getBezierPath, type EdgeProps, type Node, type NodeProps } from "@xyflow/react";
import { Cast, Circle, Disc3, Eye, FolderOpen, Globe, Headphones, Mic, MicOff, Music, Pencil, Radio, Split, Square, Volume2, VolumeX, X } from "lucide-react";
import { createContext, useCallback, useContext, useState } from "react";
import { run, useLive } from "./api";
import { effect, type Param } from "./effects";
import { isSink, isSource, splitName } from "./graph";
import { AppIcon, Band, DeviceMenu, Fader, Knob, Levels, clock, percent } from "./parts";
import type { GraphNode, State } from "./types";

export type BlockNode = Node<{ node: GraphNode; streams: boolean }, "block">;

type Edit = {
  patch: (id: string, patch: Partial<GraphNode>, tag: string) => void; remove: (id: string) => void;
  inputs: (id: string) => { id: string; name: string }[];
};
export const EditContext = createContext<Edit>({ patch: () => {}, remove: () => {}, inputs: () => [] });

/** The sound goes down: in by the top, out by the bottom. */
function Jacks({ type }: { type: "source" | "target" }) {
  const position = type === "source" ? Position.Bottom : Position.Top;
  return ([0, 1] as const).map((c) => (
    <Handle key={c} type={type} id={String(c)} position={position} className={`jack ${c ? "right" : "left"}`}
      title={c ? "Droite" : "Gauche"} />
  ));
}

function Module(p: {
  node: GraphNode; icon: React.ReactNode; title: string; detail?: string; width: string; dim?: boolean;
  action?: React.ReactNode; children?: React.ReactNode;
}) {
  const { patch, remove } = useContext(EditContext);
  const [name, setName] = useState<string | null>(null);
  const { kind, id } = p.node;
  const fx = !isSource(kind) && !isSink(kind);
  const renames = fx || kind === "cast";
  return (
    <div className={`module group ${fx ? "effect" : ""} ${p.width} px-3.5 ${isSource(kind) ? "pt-3" : "pt-5"} ${isSink(kind) ? "pb-3" : "pb-5"}`}>
      {!isSource(kind) && <Jacks type="target" />}
      <div className="flex items-center gap-2.5">
        {p.icon}
        <div className="min-w-0 flex-1 leading-tight">
          {name === null
            ? <p className="truncate text-[15px]" title={p.title} onDoubleClick={() => renames && setName(p.title)}>{p.title}</p>
            : <input autoFocus aria-label="Nom du bloc" maxLength={40} value={name} onChange={(e) => setName(e.target.value)} onFocus={(e) => e.target.select()}
                onBlur={() => { patch(id, { name: name.trim() || (effect(kind)?.label ?? "Cascadio") }, ""); setName(null); }}
                onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); if (e.key === "Escape") setName(null); }}
                className="nodrag w-full rounded bg-well px-1.5 text-[15px] text-cream" />}
          {p.detail && <p className="soft truncate text-xs" title={p.detail}>{p.detail}</p>}
        </div>
        {renames && name === null && <button className="nodrag soft -mr-2 grid size-6 shrink-0 place-items-center rounded opacity-0 hover:!opacity-100 focus-visible:opacity-100 group-hover:opacity-70"
          aria-label={`Renommer ${p.title}`} title="Renommer" onClick={() => setName(p.title)}><Pencil size={13} /></button>}
        <button className="nodrag soft -mr-1.5 grid size-6 place-items-center rounded opacity-0 hover:!opacity-100 focus-visible:opacity-100 group-hover:opacity-70"
          aria-label={`Retirer ${p.title}`} title="Retirer du schéma" onClick={() => remove(id)}><X size={15} /></button>
        {p.action}
      </div>
      <div className={`space-y-2 ${p.children ? "mt-2.5" : ""} ${p.dim ? "opacity-45" : ""}`}>{p.children}</div>
      {!isSink(kind) && <Jacks type="source" />}
    </div>
  );
}

function Mute({ on, name, mic, onClick }: { on: boolean; name: string; mic?: boolean; onClick: () => void }) {
  const [Off, On] = mic ? [MicOff, Mic] : [VolumeX, Volume2];
  return (
    <button onClick={onClick} aria-pressed={on} aria-label={`Couper ${name}`} title={mic ? (on ? "Rallumer le micro" : "Couper le micro") : on ? "Remettre le son" : "Couper le son"}
      className={`nodrag mt-4 grid size-[26px] shrink-0 place-items-center rounded ${on ? "bg-amber text-coal" : "soft hover:bg-black/10"}`}>
      {on ? <Off size={16} /> : <On size={16} />}
    </button>
  );
}

export function AppVolume({ exe, name, volume, muted }: { exe: string; name: string; volume: number; muted: boolean }) {
  const level = useCallback((s: State) => s.apps.find((a) => a.exe === exe)?.level, [exe]);
  return (
    <div className="flex gap-2">
      <Mute on={muted} name={name} onClick={() => run("set_app", { exe, muted: !muted })} />
      <Fader label="Volume" {...percent} value={volume * 100} level={level} onChange={(v) => run("set_app", { exe, volume: v / 100 })} />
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
  const detail = !app ? "Fermée, reliée dès qu'elle jouera" : app.copied ? "Copiée : garde aussi sa place dans Windows" : undefined;
  return (
    <Module node={node} width="w-60" title={name} detail={detail} dim={!app} icon={<AppIcon exe={node.key} running={!!app} size={28} />}>
      {app && <AppVolume exe={node.key} name={name} volume={app.volume} muted={app.muted} />}
      {streams && <Fader label="Volume dans le stream" {...percent} max={200} value={(node.params.stream ?? 1) * 100}
        onChange={(v) => patch(node.id, { params: { ...node.params, stream: v / 100 } }, `${node.id}.stream`)} />}
    </Module>
  );
}

function MicBlock({ node }: { node: GraphNode }) {
  const { patch } = useContext(EditContext);
  const mic = useLive((s) => { const m = s.mics.find((x) => x.id === node.key); return m && { default: m.default, muted: m.muted }; });
  const level = useCallback((s: State) => s.mics.find((m) => m.id === node.key)?.level, [node.key]);
  const name = splitName(node.name)[0];
  const detail = !mic ? "Micro débranché" : mic.muted ? "Coupé dans tout Windows" : mic.default ? "Micro par défaut de Windows" : "Micro";
  return (
    <Module node={node} width="w-60" title={name} detail={detail} dim={!mic} icon={<Mic size={24} aria-hidden />}>
      <div className="flex gap-2">
        {mic && <Mute mic on={mic.muted} name={name} onClick={() => run("set_device", { id: node.key, muted: !mic.muted })} />}
        <Fader label="Volume" {...percent} max={200} value={(node.params.volume ?? 1) * 100} level={level}
          onChange={(v) => patch(node.id, { params: { ...node.params, volume: v / 100 } }, `${node.id}.volume`)} />
      </div>
    </Module>
  );
}

function SoundsBlock({ node }: { node: GraphNode }) {
  const { patch } = useContext(EditContext);
  const level = useCallback((s: State) => s.levels[node.id], [node.id]);
  return (
    <Module node={node} width="w-60" title="Soundboard" detail="Sons à lancer d'un clic" icon={<Music size={24} aria-hidden />}>
      <Fader label="Volume" {...percent} max={200} def={50} value={(node.params.volume ?? 0.5) * 100} level={level}
        onChange={(v) => patch(node.id, { params: { ...node.params, volume: v / 100 } }, `${node.id}.volume`)} />
    </Module>
  );
}

/** Being on the table is what makes this PC visible on the phones, under the name of the block. */
function CastBlock({ node }: { node: GraphNode }) {
  const { patch } = useContext(EditContext);
  const level = useCallback((s: State) => s.levels[node.id], [node.id]);
  return (
    <Module node={node} width="w-60" title={node.name} detail="YouTube du téléphone" icon={<Cast size={24} aria-hidden />}
      action={<button className="nodrag soft grid size-6 shrink-0 place-items-center rounded hover:bg-black/10" aria-label="Voir ou cacher la vidéo" title="Voir ou cacher la vidéo"
        onClick={() => run("toggle_video")}><Eye size={16} /></button>}>
      <p className="soft text-xs">Dans l'appli YouTube, touche Caster puis choisis « {node.name} ». Même Wi-Fi que ce PC.</p>
      <Fader label="Volume" {...percent} max={200} value={(node.params.volume ?? 1) * 100} level={level}
        onChange={(v) => patch(node.id, { params: { ...node.params, volume: v / 100 } }, `${node.id}.volume`)} />
    </Module>
  );
}

/** Chosen in the browser, with the extension. */
function TabBlock({ node }: { node: GraphNode }) {
  const { patch } = useContext(EditContext);
  const here = useLive((s) => s.tabs.includes(node.key));
  const level = useCallback((s: State) => s.levels[node.id], [node.id]);
  return (
    <Module node={node} width="w-60" title={node.name} detail={here ? "Onglet du navigateur" : "Clique sur l'icône Cascadio dans cet onglet"} dim={!here}
      icon={<Globe size={24} aria-hidden />}>
      <Fader label="Volume" {...percent} max={200} value={(node.params.volume ?? 1) * 100} level={level}
        onChange={(v) => patch(node.id, { params: { ...node.params, volume: v / 100 } }, `${node.id}.volume`)} />
    </Module>
  );
}

function OutputBlock({ node }: { node: GraphNode }) {
  const o = useLive((s) => {
    const x = s.outputs.find((y) => y.id === node.key);
    return x && { volume: x.volume, muted: x.muted, default: x.default, stream: x.stream, hardware: x.hardware };
  });
  const level = useCallback((s: State) => s.outputs.find((x) => x.id === node.key)?.level, [node.key]);
  const [device, role] = splitName(node.name);
  const name = o?.stream ? "Sortie stream" : device;
  const detail = !o ? "Débranchée" : o.stream ? "Dans OBS : CABLE Output" : o.default ? "Sortie par défaut de Windows" : role;
  const Icon = o?.stream ? Radio : Headphones;
  return (
    <Module node={node} width="w-60" title={name} detail={detail} dim={!o} icon={<Icon size={24} aria-hidden />}>
      {o && (
        <div className="flex gap-2">
          <Mute on={o.muted} name={name} onClick={() => run("set_device", { id: node.key, muted: !o.muted })} />
          <Fader label={o.hardware ? "Volume de l'appareil" : "Volume de Windows"} {...percent} value={o.volume * 100} level={level}
            onChange={(v) => run("set_device", { id: node.key, volume: v / 100 })} />
        </div>
      )}
    </Module>
  );
}

function RecordBlock({ node }: { node: GraphNode }) {
  const seconds = useLive((s) => s.recording[node.id]);
  const on = seconds !== undefined;
  return (
    <Module node={node} width="w-60" title="Enregistrement" detail="WAV, dans Musique\Cascadio" icon={<Disc3 size={24} aria-hidden />}>
      <div className="flex gap-2">
        <button onClick={() => run("record", { id: node.id, on: !on })}
          className={`nodrag flex h-9 flex-1 items-center justify-center gap-2 rounded-md text-sm ${on ? "bg-coal text-cream" : "bg-enamel2 hover:brightness-95"}`}>
          {on ? <Square size={12} fill="currentColor" /> : <Circle size={12} fill="#d43c3c" stroke="none" />}
          {on ? `Arrêter à ${clock(seconds)}` : "Enregistrer"}
        </button>
        <button onClick={() => run("open_recordings")} title="Ouvrir le dossier" aria-label="Ouvrir le dossier des enregistrements"
          className="nodrag grid size-9 place-items-center rounded-md bg-enamel2 hover:brightness-95"><FolderOpen size={16} /></button>
      </div>
    </Module>
  );
}

const show = (p: Param) => (v: number) => {
  if (p.key === "position") return v === 0 ? "Centre" : `${Math.abs(v)} %`;
  if (p.key === "level" && v <= p.min) return "Muet";
  return `${p.step < 1 && v % 1 ? v.toFixed(1).replace(".", ",") : Math.round(v)} ${p.unit}`;
};

function EffectBlock({ node }: { node: GraphNode }) {
  const { patch } = useContext(EditContext);
  const fx = effect(node.kind)!;
  const eq = node.kind === "eq";
  const level = useCallback((s: State) => s.levels[node.id], [node.id]);
  const controls = fx.params.map((p) => {
    const c = {
      label: p.label, value: node.params[p.key] ?? p.def, min: p.min, max: p.max, step: p.step, def: p.def, format: show(p),
      onChange: (v: number) => patch(node.id, { params: { ...node.params, [p.key]: v } }, `${node.id}.${p.key}`),
    };
    if (eq) return <Band key={p.key} {...c} />;
    return p.key === "position"
      ? <div key={p.key} className="basis-full"><Fader {...c} ends={["Gauche", "Droite"]} /></div>
      : <Knob key={p.key} {...c} />;
  });
  const power = (
    <button aria-pressed={!node.off} onClick={() => patch(node.id, { off: !node.off }, "")} title={node.off ? "Remettre l'effet" : "Écouter sans l'effet"}
      className={`nodrag h-6 rounded px-2 text-xs ${node.off ? "bg-well text-mute" : "bg-amber text-coal"}`}>{node.off ? "Coupé" : "Actif"}</button>
  );
  return (
    <Module node={node} width={eq ? "w-80" : "w-64"} title={node.name} dim={node.off} action={power} icon={<fx.icon size={20} className="shrink-0" aria-hidden />}
      detail={node.name !== fx.label ? fx.label : fx.params.length ? undefined : "Garde la voix, enlève le bruit"}>
      {eq && <Fader label="Basses" value={node.params["64"] ?? 0} min={-12} max={12} step={0.5} def={0} format={(v) => `${v > 0 ? "+" : ""}${String(v).replace(".", ",")} dB`}
        onChange={(v) => patch(node.id, { params: { ...node.params, 32: v, 64: v, 125: v / 2 } }, `${node.id}.bass`)} />}
      {controls.length > 0 && <div className={`flex ${eq ? "justify-between" : "flex-wrap justify-center gap-x-1 gap-y-2"}`}>{controls}</div>}
      <div className="relative h-3 [&>.groove]:!inset-0 [&>.groove]:!py-0.5 fader"><Levels level={level} /></div>
    </Module>
  );
}

/** Like the switch of the engine: the first input when the chosen one is gone. */
function SwitchBlock({ node }: { node: GraphNode }) {
  const { patch, inputs } = useContext(EditContext);
  const level = useCallback((s: State) => s.levels[node.id], [node.id]);
  const all = inputs(node.id);
  const chosen = all.find((i) => i.id === node.key) ?? all[0];
  return (
    <Module node={node} width="w-64" title={node.name} detail="Un seul passe à la fois" icon={<Split size={20} className="shrink-0" aria-hidden />}>
      {all.length < 2 && <p className="soft text-xs">Branche au moins deux micros au-dessus.</p>}
      <div role="radiogroup" aria-label="Ce qui passe" className="space-y-1">
        {all.map((i) => (
          <button key={i.id} role="radio" aria-checked={i === chosen} title={i.name} onClick={() => patch(node.id, { key: i.id }, "")}
            className={`nodrag block h-8 w-full truncate rounded px-2.5 text-left text-sm ${i === chosen ? "bg-amber text-coal" : "bg-well text-mute hover:text-cream"}`}>{i.name}</button>
        ))}
      </div>
      <div className="relative h-3 [&>.groove]:!inset-0 [&>.groove]:!py-0.5 fader"><Levels level={level} /></div>
    </Module>
  );
}

export function Block({ data: { node, streams } }: NodeProps<BlockNode>) {
  if (node.kind === "app") return <AppBlock node={node} streams={streams} />;
  if (node.kind === "mic") return <DeviceMenu id={node.key}><MicBlock node={node} /></DeviceMenu>;
  if (node.kind === "sounds") return <SoundsBlock node={node} />;
  if (node.kind === "cast") return <CastBlock node={node} />;
  if (node.kind === "tab") return <TabBlock node={node} />;
  if (node.kind === "output") return <DeviceMenu id={node.key}><OutputBlock node={node} /></DeviceMenu>;
  if (node.kind === "record") return <RecordBlock node={node} />;
  if (node.kind === "switch") return <SwitchBlock node={node} />;
  return <EffectBlock node={node} />;
}

export function Cable(e: EdgeProps) {
  const [path] = getBezierPath(e);
  return (
    <>
      <path d={path} className="cable sleeve" />
      <path d={path} className="cable core" />
      <BaseEdge path={path} interactionWidth={16} style={{ stroke: "none" }} />
    </>
  );
}
