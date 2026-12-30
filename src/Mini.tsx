import { Maximize2 } from "lucide-react";
import { run, useLive, useCascadio, useProblem } from "./api";
import { AppVolume } from "./blocks";
import { addNode, linked, reaches, splitName, toggleLink } from "./graph";
import { AppIcon, Problem } from "./parts";
import { Logo, Power } from "./TopBar";

export function Mini() {
  const { settings, setGraph, setEnabled } = useCascadio();
  const problem = useProblem();
  const apps = useLive((s) => s.apps.map(({ exe, name, volume, muted }) => ({ exe, name, volume, muted })));
  const outputs = useLive((s) => s.outputs.map(({ id, name, stream }) => ({ id, name, stream })));
  if (!settings) return null;
  const { graph, enabled } = settings;

  const toggle = (exe: string, name: string, o: { id: string; name: string }) => setGraph(
    toggleLink(addNode(addNode(graph, "output", o.id, o.name), "app", exe, name), `app:${exe}`, `output:${o.id}`));

  return (
    <div className="flex h-full flex-col">
      <header className="flex h-13 shrink-0 items-center gap-2 pl-3.5 pr-2">
        <div className="flex-1"><Logo /></div>
        <Power on={enabled} onChange={setEnabled} />
        <button onClick={() => run("open_main")} className="icon-button" aria-label="Ouvrir la table" title="Ouvrir la table"><Maximize2 size={16} /></button>
      </header>
      {problem && <Problem text={problem} />}
      <ul className="flex-1 space-y-2.5 overflow-y-auto px-3 pb-3">
        {apps.length === 0 && <li className="p-4 text-mute">Aucune application n'utilise le son pour l'instant.</li>}
        {apps.map((a) => (
          <li key={a.exe} className="module p-3">
            <div className="mb-1.5 flex items-center gap-2.5">
              <AppIcon exe={a.exe} running size={24} />
              <span className="min-w-0 flex-1 truncate text-[15px]">{a.name}</span>
            </div>
            <AppVolume {...a} />
            <div className="mt-2 flex flex-wrap gap-1.5">
              {outputs.map((o) => {
                const [from, to] = [`app:${a.exe}`, `output:${o.id}`];
                const on = linked(graph, from, to);
                const through = !on && reaches(graph, from, to);
                return (
                  <button key={o.id} aria-pressed={on || through}
                    title={through ? `${o.name} : passe par des effets, ouvre la table pour changer` : o.name}
                    onClick={() => (through ? run("open_main") : toggle(a.exe, a.name, o))}
                    className={`max-w-44 truncate rounded-md px-2.5 py-1 text-xs ${on || through ? "bg-coal text-cream" : "bg-enamel2 text-coal hover:brightness-95"}`}>
                    {o.stream ? "Stream" : splitName(o.name)[0]}{through && " + effets"}
                  </button>
                );
              })}
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}
