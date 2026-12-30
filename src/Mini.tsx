import { Maximize2, Pause, Play } from "lucide-react";
import { useAiguillage } from "./api";
import { addNode, lineColor, linked, nodeId, splitName, toggleLink } from "./graph";
import { AppIcon, Meter, Problem, Volume } from "./parts";
import type { AppState, OutputState } from "./types";

export function Mini() {
  const { state, settings, setGraph, setEnabled, run, error } = useAiguillage();
  if (!settings) return null;
  const { graph, enabled } = settings;
  // Outputs are added first, all at once, so that each keeps the same color here and on the map.
  const full = state.outputs.reduce((g, o) => addNode(g, "output", o.id, o.name), graph);

  const toggle = (a: AppState, o: OutputState) =>
    setGraph(toggleLink(addNode(full, "app", a.exe, a.name), nodeId("app", a.exe), nodeId("output", o.id)));

  return (
    <div className="flex h-full flex-col border border-edge bg-panel">
      <header className="flex items-center gap-1 border-b border-edge px-3 py-2">
        <h1 className="flex-1 text-base font-semibold">Aiguillage</h1>
        <button onClick={() => setEnabled(!enabled)}
          className="flex items-center gap-1.5 rounded px-2 py-1 hover:bg-raised">
          {enabled ? <Pause size={16} /> : <Play size={16} />}{enabled ? "Pause" : "Reprendre"}
        </button>
        <button onClick={() => run("open_main")} className="flex items-center gap-1.5 rounded px-2 py-1 hover:bg-raised">
          <Maximize2 size={16} />Schéma
        </button>
      </header>
      {error && <Problem text={error} />}
      <ul className={`flex-1 divide-y divide-edge overflow-y-auto ${enabled ? "" : "opacity-50"}`}>
        {state.apps.length === 0 && <li className="p-6 text-soft">Aucune application n'utilise le son pour l'instant.</li>}
        {state.apps.map((a) => (
          <li key={a.exe} className="space-y-2 px-3 py-3">
            <div className="flex items-center gap-3">
              <AppIcon exe={a.exe} running size={24} />
              <div className="min-w-0 flex-1">
                <p className="truncate font-medium">{a.name}</p>
                <Meter peak={a.muted ? 0 : a.peak} color="var(--color-ink)" />
              </div>
            </div>
            <Volume label={a.name} value={a.volume} muted={a.muted}
              onChange={(volume) => run("set_app", { exe: a.exe, volume })}
              onMute={() => run("set_app", { exe: a.exe, muted: !a.muted })} />
            <div className="flex flex-wrap gap-1.5">
              {state.outputs.map((o) => {
                const on = linked(graph, nodeId("app", a.exe), nodeId("output", o.id));
                const color = lineColor(full, o.id, o.stream);
                return (
                  <button key={o.id} aria-pressed={on} title={o.name} onClick={() => toggle(a, o)}
                    className="max-w-40 truncate rounded-full border-2 px-2.5 py-0.5 text-xs"
                    style={on ? { background: color, borderColor: color, color: "#15181d", fontWeight: 600 } : { borderColor: color }}>
                    {o.stream ? "Stream" : splitName(o.name)[0]}
                  </button>
                );
              })}
            </div>
            {a.stuck && <p className="text-xs text-warn">Relance {a.name} pour qu'elle change de sortie.</p>}
          </li>
        ))}
      </ul>
    </div>
  );
}
