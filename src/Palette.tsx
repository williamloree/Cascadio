import { Disc3, Headphones, Mic, Plus, Radio, SlidersHorizontal, Volume2, type LucideIcon } from "lucide-react";
import { useRef } from "react";
import { useLive } from "./api";
import { EFFECTS } from "./effects";
import { splitName } from "./graph";
import { AppIcon } from "./parts";
import type { Graph, Kind } from "./types";

export type Item = { kind: Kind; key: string; name: string };
export const DRAG = "application/x-patchou";

type Row = Item & { title: string; help: string; icon: React.ReactNode };

export function Palette({ graph, onAdd, onCable }: { graph: Graph; onAdd: (i: Item) => void; onCable: () => void }) {
  const found = useLive((s) => ({
    apps: s.apps.map((a) => ({ exe: a.exe, name: a.name })),
    mics: s.mics.map((m) => ({ id: m.id, name: m.name })),
    outputs: s.outputs.map((o) => ({ id: o.id, name: o.name, stream: o.stream })),
  }));
  const list = useRef<HTMLDivElement>(null);
  const icon = (I: LucideIcon, tone: string) => <I size={16} className={tone} aria-hidden />;

  const sections: { id: string; title: string; icon: LucideIcon; tone: string; rows: Row[]; empty?: string }[] = [
    { id: "sources", title: "Sources", icon: Mic, tone: "text-emerald-400", empty: "Lance une application qui joue du son.",
      rows: [
        ...found.apps.map((a): Row => ({ kind: "app", key: a.exe, name: a.name, title: a.name, help: a.exe, icon: <AppIcon exe={a.exe} running size={16} /> })),
        ...found.mics.map((m): Row => {
          const [title, role] = splitName(m.name);
          return { kind: "mic", key: m.id, name: m.name, title, help: role || "Micro", icon: icon(Mic, "text-emerald-400") };
        }),
      ] },
    { id: "sinks", title: "Sorties", icon: Volume2, tone: "text-sky-400",
      rows: [
        ...found.outputs.map((o): Row => {
          const [title, role] = splitName(o.name);
          return o.stream
            ? { kind: "output", key: o.id, name: o.name, title: "Sortie stream", help: "Ce que tes spectateurs entendent dans OBS.", icon: icon(Radio, "text-sky-400") }
            : { kind: "output", key: o.id, name: o.name, title, help: role || "Sortie", icon: icon(Headphones, "text-sky-400") };
        }),
        { kind: "record", key: "", name: "Enregistrement", title: "Enregistrement", help: "Écrit le son dans un fichier WAV.", icon: icon(Disc3, "text-sky-400") },
      ] },
    { id: "effects", title: "Effets", icon: SlidersHorizontal, tone: "text-violet-400",
      rows: EFFECTS.map((e): Row => ({ kind: e.kind, key: "", name: e.label, title: e.label, help: e.help, icon: icon(e.icon, "text-violet-400") })) },
  ];
  const placed = (r: Row) => r.key !== "" && graph.nodes.some((n) => n.kind === r.kind && n.key === r.key);

  return (
    <aside className="flex w-72 shrink-0 flex-col border-l border-n100 bg-ground">
      <nav className="flex gap-1 border-b border-n100 px-4 py-2.5" aria-label="Aller à">
        {sections.map((s) => (
          <button key={s.id} title={s.title} aria-label={s.title}
            onClick={() => list.current?.querySelector(`#${s.id}`)?.scrollIntoView({ behavior: "smooth" })}
            className={`flex flex-1 justify-center rounded-lg bg-n100 py-1.5 hover:bg-n300 ${s.tone}`}><s.icon size={16} /></button>
        ))}
      </nav>
      <div ref={list} className="flex-1 space-y-5 overflow-y-auto p-4">
        {sections.map((s) => (
          <section key={s.id} id={s.id} className="scroll-mt-4">
            <h2 className="mb-2 text-xs font-semibold text-soft">{s.title}</h2>
            <ul className="space-y-1.5">
              {s.rows.map((r) => {
                const used = placed(r);
                const { kind, key, name } = r;
                return (
                  <li key={`${kind}:${key}`} draggable={!used}
                    onDragStart={(e) => { e.dataTransfer.setData(DRAG, JSON.stringify({ kind, key, name })); e.dataTransfer.effectAllowed = "move"; }}
                    className={`flex items-start gap-2 rounded-lg bg-n100 py-2 pl-3 pr-2 ${used ? "" : "cursor-grab hover:bg-n200"}`}>
                    <span className="mt-0.5 shrink-0">{r.icon}</span>
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-sm font-medium" title={name}>{r.title}</span>
                      <span className="block truncate text-[11px] text-soft" title={r.help}>{used ? "Déjà sur le schéma" : r.help}</span>
                    </span>
                    {!used && (
                      <button onClick={() => onAdd({ kind, key, name })} aria-label={`Ajouter ${r.title}`}
                        className="grid size-6 place-items-center rounded text-soft hover:bg-n300 hover:text-ink"><Plus size={16} /></button>
                    )}
                  </li>
                );
              })}
            </ul>
            {!s.rows.length && <p className="text-xs text-soft">{s.empty}</p>}
            {s.id === "sinks" && found.outputs.length > 0 && !found.outputs.some((o) => o.stream) && (
              <button onClick={onCable} className="button mt-2 w-full"><Radio size={14} />Créer la sortie stream</button>
            )}
          </section>
        ))}
        <p className="text-[11px] text-soft">Glisse un bloc sur le schéma, ou clique sur +. Un effet lâché sur un câble se place dessus.</p>
      </div>
    </aside>
  );
}
