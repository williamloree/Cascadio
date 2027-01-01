import { Import, Share2 } from "lucide-react";
import { useState } from "react";
import { call } from "./api";
import { cleaned, insertAfter, isSink, patchNode, reaches } from "./graph";
import { Remove } from "./TopBar";
import type { Graph, Settings, Voice } from "./types";

type Props = { settings: Settings; graph: Graph; setGraph: (g: Graph) => void };

const paramsOf = ({ pitch, robot, radio, echo }: Voice) => ({ pitch, robot, radio, echo });

/** Ready-made settings for the voice changer, and the user's own. */
export function VoicePanel({ settings, graph, setGraph }: Props) {
  const mic = graph.nodes.find((n) => n.kind === "mic");
  const blocks = graph.nodes.filter((n) => n.kind === "voice");
  const heard = blocks.some((b) => graph.nodes.some((n) => isSink(n.kind) && reaches(graph, b.id, n.id)));
  const current = (v: Voice) => blocks.length > 0 && blocks.every((b) =>
    Object.entries(paramsOf(v)).every(([k, x]) => (b.params[k] ?? 0) === x));
  const pick = (v: Voice) => setGraph(blocks.reduce((g, b) => patchNode(g, b.id, { params: paramsOf(v), off: false }), graph));
  const [name, setName] = useState("");
  const [problem, setProblem] = useState("");
  const act = (cmd: string, args?: Record<string, unknown>) => {
    setProblem("");
    return call(cmd, args).catch((e) => setProblem(String(e)));
  };
  const save = (e: React.FormEvent) => {
    e.preventDefault();
    const { pitch = 0, robot = 0, radio = 0, echo = 0 } = blocks[0].params;
    setProblem("");
    call("save_voice", { voice: { name, pitch, robot, radio, echo } }).then(() => setName(""), (x) => setProblem(String(x)));
  };
  return (
    <aside aria-label="Voix" className="flex w-80 shrink-0 flex-col gap-3 overflow-y-auto bg-well p-3 text-sm">
      <h2 className="text-lg leading-8">Voix</h2>

      {!blocks.length
        ? <div className="space-y-2 rounded-md bg-desk2 p-3">
            {mic
              ? <>
                  <p>Le modificateur de voix se place entre ton micro et ses sorties.</p>
                  <button className="button main w-full" onClick={() => setGraph(insertAfter(graph, "voice", "Modificateur de voix", cleaned(graph, mic.id)))}>Le placer après mon micro</button>
                </>
              : <p>Pose d'abord ton micro sur la table : il est en haut, dans « Ce qui joue ».</p>}
          </div>
        : !heard
          ? <p className="rounded-md bg-desk2 p-3">Personne ne t'entend : tire un câble du modificateur de voix vers une sortie.</p>
          : !settings.enabled && <p className="rounded-md bg-desk2 p-3">Cascadio est arrêté : mets l'interrupteur sur « En marche ».</p>}

      <ul className="grid grid-cols-2 gap-2">
        {settings.voices.map((v) => (
          <li key={v.name} className="group overflow-hidden rounded-md bg-desk3">
            <button aria-pressed={current(v)} disabled={!blocks.length} onClick={() => pick(v)}
              title={v.name} className={`h-12 w-full truncate px-2 ${current(v) ? "bg-amber text-coal" : "enabled:hover:brightness-115"}`}>{v.name}</button>
            {v.own && (
              <div className="flex h-7 items-center justify-end bg-desk2 text-mute">
                <Remove name={v.name} onConfirm={() => act("remove_voice", { name: v.name })} />
                <button className="mr-1 rounded p-1 hover:text-cream" aria-label={`Partager ${v.name}`} title="Partager : enregistrer dans un fichier"
                  onClick={() => act("export_voice", { name: v.name })}><Share2 size={13} /></button>
              </div>
            )}
          </li>
        ))}
      </ul>
      <p className="text-mute">Pour ajuster, tourne les boutons du bloc sur la table.</p>
      {blocks.length > 0 && (
        <form onSubmit={save} className="flex gap-2">
          <input aria-label="Nom de ta voix" placeholder="Nom de ta voix" maxLength={40} required value={name}
            onChange={(e) => setName(e.target.value)} className="h-8 min-w-0 flex-1 rounded-md bg-desk2 px-2.5" />
          <button className="button main" title="Garder les réglages actuels du bloc">Enregistrer</button>
        </form>
      )}
      <button className="button" onClick={() => act("import_voice")}><Import size={15} />Importer une voix</button>
      {problem && <p role="alert" className="rounded-md bg-amber px-3 py-2 text-coal">{problem}</p>}
      <p className="text-mute">Discord ou un jeu : choisis « CABLE Output » comme micro, et relie ta voix à la sortie stream.</p>
    </aside>
  );
}
