import { cleaned, insertAfter, isSink, patchNode, reaches } from "./graph";
import { Phone, PhoneHelp } from "./parts";
import type { Graph, Settings, Voice } from "./types";

type Props = { settings: Settings; graph: Graph; setGraph: (g: Graph) => void };

const paramsOf = ({ pitch, robot, radio, echo }: Voice) => ({ pitch, robot, radio, echo });

/** Ready-made settings for the voice changer. */
export function VoicePanel({ settings, graph, setGraph }: Props) {
  const mic = graph.nodes.find((n) => n.kind === "mic");
  const blocks = graph.nodes.filter((n) => n.kind === "voice");
  const heard = blocks.some((b) => graph.nodes.some((n) => isSink(n.kind) && reaches(graph, b.id, n.id)));
  const current = (v: Voice) => blocks.length > 0 && blocks.every((b) =>
    Object.entries(paramsOf(v)).every(([k, x]) => (b.params[k] ?? 0) === x));
  const pick = (v: Voice) => setGraph(blocks.reduce((g, b) => patchNode(g, b.id, { params: paramsOf(v), off: false }), graph));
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
          <li key={v.name} className="overflow-hidden rounded-md bg-desk3">
            <button aria-pressed={current(v)} disabled={!blocks.length} onClick={() => pick(v)}
              className={`h-12 w-full px-2 ${current(v) ? "bg-amber text-coal" : "enabled:hover:brightness-115"}`}>{v.name}</button>
            <div className="flex h-7 items-center bg-desk2 pl-1 text-mute"><Phone name={v.name} args={`--voix "${v.name}"`} /></div>
          </li>
        ))}
      </ul>
      <p className="text-mute">Pour ajuster, tourne les boutons du bloc sur la table.</p>
      <p className="text-mute">Discord ou un jeu : choisis « CABLE Output » comme micro, et relie ta voix à la sortie stream.</p>
      <PhoneHelp />
    </aside>
  );
}
