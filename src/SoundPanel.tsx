import { Check, Play, Plus, Search, Square } from "lucide-react";
import { useState } from "react";
import { call, run } from "./api";
import { isSink, reaches } from "./graph";
import { SOUNDBOARD, type Item } from "./Shelves";
import { Remove } from "./TopBar";
import type { Graph, Settings } from "./types";

type Found = { name: string; path: string; file: string };

/** Beside the table, so that the cables stay in sight. */
export function SoundPanel({ settings, graph, onPick }: { settings: Settings; graph: Graph; onPick: (i: Item) => void }) {
  const { sounds, enabled } = settings;
  const block = graph.nodes.find((n) => n.kind === "sounds");
  const heard = block && graph.nodes.some((n) => isSink(n.kind) && reaches(graph, block.id, n.id));
  return (
    <aside aria-label="Soundboard" className="flex w-80 shrink-0 flex-col gap-3 overflow-y-auto bg-well p-3 text-sm">
      <div className="flex items-center justify-between">
        <h2 className="text-lg">Soundboard</h2>
        <button className="button" onClick={() => run("stop_sounds")}><Square size={11} fill="currentColor" />Tout arrêter</button>
      </div>

      {!block
        ? <div className="space-y-2 rounded-md bg-desk2 p-3">
            <p>Pour l'entendre, pose la soundboard sur la table et relie-la à une sortie.</p>
            <button className="button main w-full" onClick={() => onPick(SOUNDBOARD)}>Poser sur la table</button>
          </div>
        : !heard
          ? <p className="rounded-md bg-desk2 p-3">Personne ne l'entend : tire un câble du bloc Soundboard vers une sortie.</p>
          : !enabled && <p className="rounded-md bg-desk2 p-3">Cascadio est arrêté : mets l'interrupteur sur « En marche ».</p>}

      {sounds.length === 0
        ? <p className="text-mute">Aucun son pour l'instant. Cherches-en un ci-dessous.</p>
        : (
          <ul className="grid grid-cols-2 gap-2">
            {sounds.map((s) => (
              <li key={s.file} className="group overflow-hidden rounded-md bg-desk3">
                <button className="h-14 w-full px-2 leading-tight hover:brightness-115 active:bg-amber active:text-coal" title={s.name}
                  onClick={() => run("play_sound", { name: s.name })}><span className="line-clamp-2 break-words">{s.name}</span></button>
                <div className="flex h-7 items-center justify-end bg-desk2 text-mute">
                  <Remove name={s.name} onConfirm={() => run("remove_sound", { name: s.name })} />
                </div>
              </li>
            ))}
          </ul>
        )}

      <Library owned={sounds.map((s) => s.file)} />
    </aside>
  );
}

function Library({ owned }: { owned: string[] }) {
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<Found[] | null>(null);
  const [busy, setBusy] = useState("");
  const [problem, setProblem] = useState("");
  const wait = (what: string, job: Promise<unknown>) => {
    setBusy(what);
    setProblem("");
    job.catch((e) => setProblem(String(e))).finally(() => setBusy(""));
  };
  const search = (e: React.FormEvent) => {
    e.preventDefault();
    wait("search", call<Found[]>("search_sounds", { query }).then((f) => setFound(f ?? [])));
  };
  return (
    <section aria-label="Ajouter un son" className="space-y-2 border-t border-desk3 pt-3">
      <h3>Ajouter depuis Myinstants</h3>
      <form onSubmit={search} className="flex gap-2">
        <input type="search" aria-label="Chercher un son" placeholder="Vide : les plus populaires" maxLength={100} value={query}
          onChange={(e) => setQuery(e.target.value)} className="h-8 min-w-0 flex-1 rounded-md bg-desk2 px-2.5" />
        <button className="button main !px-2.5" aria-label="Chercher" title="Chercher" disabled={!!busy}><Search size={15} /></button>
      </form>
      <p role="status" className="text-mute empty:hidden">
        {busy === "search" ? "Recherche…" : busy ? "Téléchargement…" : found?.length === 0 ? "Aucun son trouvé." : ""}
      </p>
      {problem && <p role="alert" className="rounded-md bg-amber px-3 py-2 text-coal">{problem}</p>}
      <ul>
        {found?.map((f) => (
          <li key={f.file} className="flex items-center gap-2 rounded-md pl-2 hover:bg-desk2">
            <span className="min-w-0 flex-1 truncate" title={f.name}>{f.name}</span>
            <button className="icon-button" disabled={!!busy} aria-label={`Lancer ${f.name}`} title="Lancer sans l'ajouter"
              onClick={() => wait(f.file, call("try_sound", { path: f.path }))}><Play size={15} /></button>
            {owned.includes(f.file)
              ? <span className="grid size-8 place-items-center text-mute"><Check size={15} aria-label="déjà ajouté" /></span>
              : <button className="icon-button" disabled={!!busy} aria-label={`Ajouter ${f.name}`} title="Ajouter"
                  onClick={() => wait(f.file, call("add_sound", { name: f.name, path: f.path }))}><Plus size={16} /></button>}
          </li>
        ))}
      </ul>
    </section>
  );
}
