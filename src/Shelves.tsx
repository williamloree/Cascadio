import { Cast, Check, Disc3, Globe, Headphones, Mic, Music, Plus, Radio, SlidersHorizontal } from "lucide-react";
import { useLive } from "./api";
import { EFFECTS } from "./effects";
import { splitName } from "./graph";
import { AppIcon, DeviceMenu } from "./parts";
import type { Graph, Kind } from "./types";

export type Item = { kind: Kind; key: string; name: string };
export const SOUNDBOARD: Item = { kind: "sounds", key: "board", name: "Soundboard" };
/** `key`: `APP` in `cast.rs`. */
const YOUTUBE: Item = { kind: "cast", key: "youtube", name: "Cascadio" };
export const DRAG = "application/x-cascadio";

type Pick = { graph: Graph; onPick: (i: Item, placed?: string) => void };

const drag = (i: Item) => ({
  draggable: true,
  onDragStart: (e: React.DragEvent) => {
    e.dataTransfer.setData(DRAG, JSON.stringify(i));
    e.dataTransfer.effectAllowed = "move";
  },
});

function Chip({ item, title, icon, graph, onPick }: Pick & { item: Item; title: string; icon: React.ReactNode }) {
  const placed = item.key ? graph.nodes.find((n) => n.kind === item.kind && n.key === item.key)?.id : undefined;
  return (
    <button className={`chip ${placed ? "placed" : ""}`} onClick={() => onPick(item, placed)} {...(placed ? {} : drag(item))}
      title={placed ? `${item.name} : montrer sur la table` : `${item.name} : clique ou glisse sur la table`}>
      <span className="shrink-0">{icon}</span>
      <span className="truncate">{title}</span>
      {placed ? <Check size={14} className="shrink-0" aria-label="sur la table" /> : <Plus size={14} className="shrink-0 text-mute" aria-hidden />}
    </button>
  );
}

const sideways = (e: React.WheelEvent) => { e.currentTarget.scrollLeft += e.deltaY; };
const SHELF = "shelf flex h-14 shrink-0 items-center gap-2 overflow-x-auto bg-well pl-3";
const LABEL = "w-[76px] shrink-0 text-sm text-mute";

/** What plays, at the top of the desk. */
export function Sources({ onTabs, ...p }: Pick & { onTabs: () => void }) {
  const tabs = useLive((s) => s.tabs);
  const apps = useLive((s) => s.apps.map((a) => ({ exe: a.exe, name: a.name })));
  const mics = useLive((s) => s.mics.map((m) => ({ id: m.id, name: m.name })));
  return (
    <section aria-label="Sources" className={SHELF} onWheel={sideways}>
      <h2 className={LABEL}>Ce qui joue</h2>
      <Chip {...p} item={YOUTUBE} title="YouTube du téléphone" icon={<Cast size={17} />} />
      {apps.length === 0 && <p className="text-sm text-mute">Lance une application qui joue du son, elle apparaîtra ici.</p>}
      {apps.map((a) => <Chip key={a.exe} {...p} item={{ kind: "app", key: a.exe, name: a.name }} title={a.name} icon={<AppIcon exe={a.exe} running />} />)}
      {tabs.map((t) => <Chip key={t} {...p} item={{ kind: "tab", key: t, name: t }} title={t} icon={<Globe size={17} />} />)}
      {mics.map((m) => <DeviceMenu key={m.id} id={m.id}><Chip {...p} item={{ kind: "mic", key: m.id, name: m.name }} title={splitName(m.name)[0]} icon={<Mic size={17} />} /></DeviceMenu>)}
      <Chip {...p} item={SOUNDBOARD} title="Soundboard" icon={<Music size={17} />} />
      <button onClick={onTabs} title="Séparer les onglets de Chrome, Edge, Brave ou Opera" className="chip !cursor-pointer !bg-transparent !text-mute hover:!text-cream">
        <Globe size={15} />Onglets du navigateur</button>
    </section>
  );
}

/** Where it goes, at the bottom. */
export function Outputs({ onCable, onDevices, ...p }: Pick & { onCable: () => void; onDevices: () => void }) {
  const outputs = useLive((s) => s.outputs.map((o) => ({ id: o.id, name: o.name, stream: o.stream })));
  return (
    <section aria-label="Sorties" className={SHELF} onWheel={sideways}>
      <h2 className={LABEL}>Où ça sort</h2>
      {outputs.map((o) => <DeviceMenu key={o.id} id={o.id}><Chip {...p} item={{ kind: "output", key: o.id, name: o.name }}
        title={o.stream ? "Sortie stream" : splitName(o.name)[0]} icon={o.stream ? <Radio size={17} /> : <Headphones size={17} />} /></DeviceMenu>)}
      <Chip {...p} item={{ kind: "record", key: "", name: "Enregistrement" }} title="Enregistrement" icon={<Disc3 size={17} />} />
      {outputs.length > 0 && !outputs.some((o) => o.stream) && (
        <button onClick={onCable} className="button main shrink-0 !rounded-full"><Radio size={15} />Créer la sortie stream</button>
      )}
      <button onClick={onDevices} title="Activer ou désactiver des sorties et des micros dans Windows" className="chip !cursor-pointer !bg-transparent !text-mute hover:!text-cream">
        <SlidersHorizontal size={15} />Gérer les appareils</button>
    </section>
  );
}

/** What changes the sound, on the way. */
export function Effects({ onPick }: Pick) {
  return (
    <section aria-label="Effets" className="flex w-[88px] shrink-0 flex-col overflow-y-auto overflow-x-hidden bg-well px-1.5 pb-2">
      {EFFECTS.map((e) => {
        const item = { kind: e.kind, key: "", name: e.label };
        return (
          <button key={e.kind} {...drag(item)} onClick={() => onPick(item)} title={`${e.label} : ${e.help}`}
            className="flex cursor-grab flex-col items-center gap-0.5 rounded-md px-1 py-1.5 text-mute hover:bg-desk2 hover:text-cream">
            <e.icon size={18} aria-hidden />
            <span className="w-full text-center text-[11px] leading-tight">{e.label}</span>
          </button>
        );
      })}
    </section>
  );
}
