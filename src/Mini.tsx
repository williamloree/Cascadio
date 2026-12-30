import { Maximize2, Volume2, VolumeX } from "lucide-react";
import { run, useLive, usePatchou, useProblem } from "./api";
import { addNode, linked, reaches, splitName, toggleLink } from "./graph";
import { AppIcon, Meter, Problem, Slider, pct } from "./parts";
import { Logo } from "./TopBar";

export function Mini() {
  const { settings, setGraph, setEnabled } = usePatchou();
  const problem = useProblem();
  const apps = useLive((s) => s.apps.map(({ exe, name, volume, muted }) => ({ exe, name, volume, muted })));
  const outputs = useLive((s) => s.outputs.map(({ id, name, stream }) => ({ id, name, stream })));
  if (!settings) return null;
  const { graph, enabled } = settings;

  const toggle = (exe: string, name: string, o: { id: string; name: string }) => setGraph(
    toggleLink(addNode(addNode(graph, "output", o.id, o.name), "app", exe, name), `app:${exe}`, `output:${o.id}`));

  return (
    <div className="flex h-full flex-col border border-n400">
      <header className="flex items-center gap-2 border-b border-ink/5 px-3 py-2">
        <div className="flex-1"><Logo /></div>
        <button onClick={() => setEnabled(!enabled)} className={`button ${enabled ? "red" : "green"}`}>{enabled ? "Arrêter" : "Activer"}</button>
        <button onClick={() => run("open_main")} className="tool" aria-label="Ouvrir le schéma" title="Ouvrir le schéma"><Maximize2 size={14} /></button>
      </header>
      {problem && <Problem text={problem} />}
      <ul className={`flex-1 space-y-1.5 overflow-y-auto p-3 ${enabled ? "" : "opacity-50"}`}>
        {apps.length === 0 && <li className="p-4 text-sm text-soft">Aucune application n'utilise le son pour l'instant.</li>}
        {apps.map((a) => (
          <li key={a.exe} className="space-y-2 rounded-xl bg-n100 p-3">
            <div className="flex items-center gap-2.5">
              <AppIcon exe={a.exe} running size={20} />
              <span className="min-w-0 flex-1 truncate text-sm font-medium">{a.name}</span>
              <button onClick={() => run("set_app", { exe: a.exe, muted: !a.muted })} aria-pressed={a.muted} aria-label={`Couper ${a.name}`}
                className={`rounded p-1 hover:bg-n300 ${a.muted ? "text-amber-400" : "text-soft"}`}>
                {a.muted ? <VolumeX size={15} /> : <Volume2 size={15} />}
              </button>
            </div>
            <div className="flex"><Meter channel={0} level={(s) => s.apps.find((x) => x.exe === a.exe)?.level} /></div>
            <Slider label="Volume" value={a.volume * 100} min={0} max={100} step={1} def={100} format={pct}
              onChange={(v) => run("set_app", { exe: a.exe, volume: v / 100 })} />
            <div className="flex flex-wrap gap-1.5">
              {outputs.map((o) => {
                const [from, to] = [`app:${a.exe}`, `output:${o.id}`];
                const on = linked(graph, from, to);
                const through = !on && reaches(graph, from, to);
                return (
                  <button key={o.id} aria-pressed={on || through}
                    title={through ? `${o.name} : passe par des effets, ouvre le schéma pour changer` : o.name}
                    onClick={() => (through ? run("open_main") : toggle(a.exe, a.name, o))}
                    className={`max-w-44 truncate rounded-full border px-2.5 py-0.5 text-xs ${on ? "border-sky-400 bg-sky-400 font-medium text-n50"
                      : through ? "border-violet-400 text-violet-300" : "border-n500 text-soft hover:bg-n300 hover:text-ink"}`}>
                    {o.stream ? "Stream" : splitName(o.name)[0]}{through && " (effets)"}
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
