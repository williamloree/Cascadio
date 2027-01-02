import { useState, type RefObject } from "react";
import { DEMO, call } from "./api";

/** Receives the sound of browser tabs, one block for each. */
export function TabsDialog({ ref, on }: { ref: RefObject<HTMLDialogElement | null>; on: boolean }) {
  const [folder, setFolder] = useState("");
  const [problem, setProblem] = useState("");
  const act = <T,>(cmd: string, args?: Record<string, unknown>) => {
    setProblem("");
    return call<T>(cmd, args).catch((e) => { setProblem(String(e)); return undefined; });
  };
  const open = () => void act<string>("open_extension").then((path) => setFolder(path ?? (DEMO ? "C:\\…\\extension-onglets" : "")));
  return (
    <dialog ref={ref} aria-labelledby="tabs-title"
      className="m-auto max-h-[85vh] w-[34rem] space-y-4 overflow-y-auto rounded-xl bg-enamel p-6 text-coal backdrop:bg-black/60">
      <h2 id="tabs-title" className="text-xl">Onglets du navigateur</h2>
      <p>Chaque onglet choisi devient un bloc à part, avec ses câbles et ses effets. Il faut Chrome, Edge, Brave ou Opera, et une petite extension à ajouter une seule fois.</p>
      <label className="flex cursor-pointer items-center gap-2.5 text-base">
        <input type="checkbox" checked={on} onChange={(e) => void act("set_tabs", { on: e.target.checked })} className="size-5 accent-coal" />
        Recevoir le son des onglets
      </label>
      <ol className="list-decimal space-y-2 pl-5">
        <li><button className="button main !inline-flex" onClick={open}>Ouvrir le dossier de l'extension</button>
          {folder && <span className="mt-1.5 block select-text break-all rounded-md bg-enamel2 px-2.5 py-1.5 text-xs">{folder}</span>}</li>
        <li>Dans le navigateur, tape <b className="select-text">chrome://extensions</b> dans la barre d'adresse, puis active le <b>mode développeur</b>.</li>
        <li>Clique sur <b>Charger l'extension non empaquetée</b> et choisis ce dossier.</li>
        <li>Dans le menu des extensions (la pièce de puzzle), épingle <b>Cascadio</b>.</li>
        <li>Sur un onglet qui joue du son, clique sur l'icône Cascadio : il apparaît en haut, dans « Ce qui joue ».</li>
      </ol>
      <p className="text-coal2">Un nouveau clic sur l'icône rend le son au navigateur. Tant que son bloc n'est relié à rien, l'onglet joue normalement.</p>
      {problem && <p role="alert" className="rounded-md bg-amber px-3 py-2">{problem}</p>}
      <div className="flex justify-end"><button onClick={() => ref.current?.close()} className="button main">Fermer</button></div>
    </dialog>
  );
}
