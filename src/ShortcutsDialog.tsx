import { X } from "lucide-react";
import { useState, type RefObject } from "react";
import { call } from "./api";
import { keysText, shortcutOf } from "./keys";
import type { Settings, Shortcut } from "./types";

type Action = Pick<Shortcut, "does" | "target"> & { label: string };

/** Shortcuts that work in every program, a game included. */
export function ShortcutsDialog({ ref, settings }: { ref: RefObject<HTMLDialogElement | null>; settings: Settings }) {
  const [waiting, setWaiting] = useState("");
  const [problem, setProblem] = useState("");
  const save = ({ does, target }: Action, keys: string | null) => {
    setWaiting("");
    setProblem("");
    call("set_shortcut", { does, target, keys }).catch((e) => setProblem(String(e)));
  };
  const onKey = (e: React.KeyboardEvent, a: Action) => {
    if (e.key === "Tab") return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") return setWaiting("");
    const s = shortcutOf(e, e.getModifierState("AltGraph"));
    if (s && "problem" in s) setProblem(s.problem);
    else if (s) save(a, s.keys);
  };
  const list = (title: string, actions: Action[]) => actions.length > 0 && (
    <section>
      <h3 className="mb-1 text-coal2">{title}</h3>
      <ul>
        {actions.map((a) => {
          const id = `${a.does}:${a.target}`;
          const keys = settings.shortcuts.find((s) => s.does === a.does && s.target === a.target)?.keys;
          const on = waiting === id;
          return (
            <li key={id} className="flex items-center gap-2 rounded-md py-1 pl-2 hover:bg-enamel2">
              <span className="min-w-0 flex-1 truncate" title={a.label}>{a.label}</span>
              <button className={`button ${on ? "main" : ""}`} aria-label={`Raccourci de ${a.label} : ${keys ? keysText(keys) : "aucun"}`}
                onClick={() => { setProblem(""); setWaiting(on ? "" : id); }} onBlur={() => setWaiting("")}
                onKeyDown={on ? (e) => onKey(e, a) : undefined}>{on ? "Appuie sur les touches…" : keys ? keysText(keys) : "Choisir"}</button>
              <button className={`grid size-8 place-items-center rounded-md hover:bg-enamel ${keys ? "" : "invisible"}`}
                aria-label={`Retirer le raccourci de ${a.label}`} title="Retirer" onClick={() => save(a, null)}><X size={15} /></button>
            </li>
          );
        })}
      </ul>
    </section>
  );
  return (
    <dialog ref={ref} aria-labelledby="shortcuts-title" onClose={() => { setWaiting(""); setProblem(""); }}
      className="m-auto max-h-[85vh] w-[34rem] space-y-4 overflow-y-auto rounded-xl bg-enamel p-6 text-coal backdrop:bg-black/60">
      <h2 id="shortcuts-title" className="text-xl">Raccourcis clavier</h2>
      <p>Ils marchent partout, même dans un jeu, tant que Cascadio est lancé.</p>
      {list("Commandes", [
        { does: "mic", target: "", label: "Couper ou rouvrir le micro" },
        { does: "stop", target: "", label: "Arrêter tous les sons" },
      ])}
      {list("Sons", settings.sounds.map((s) => ({ does: "sound", target: s.file, label: s.name })))}
      {list("Voix", settings.voices.map((v) => ({ does: "voice", target: v.name, label: v.name })))}
      <div className="sticky -bottom-6 -mx-6 -mb-6 flex items-center justify-end gap-4 bg-enamel px-6 py-4">
        {problem && <p role="alert" className="flex-1 rounded-md bg-amber px-3 py-2 text-sm">{problem}</p>}
        <button onClick={() => ref.current?.close()} className="button main">Fermer</button>
      </div>
    </dialog>
  );
}
