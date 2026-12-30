import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import { Headphones, Mic, Radio } from "lucide-react";
import { splitName } from "./graph";
import { AppIcon, Meter, Volume } from "./parts";
import type { AppState, GraphNode, MicState, OutputState } from "./types";

type Run = (cmd: string, args: Record<string, unknown>) => void;
export type BlockData = {
  node: GraphNode; color: string; run: Run; onGain: (id: string, gain: number) => void;
  app?: AppState; mic?: MicState; output?: OutputState;
};
export type BlockNode = Node<BlockData, "block">;

function text({ node, app, mic, output }: BlockData): [string, string] {
  const [device, role] = splitName(node.name);
  if (node.kind === "app") return [app?.name ?? node.name, app ? (app.peak > 0.001 ? "Joue" : "Silencieuse") : "Fermée"];
  if (node.kind === "mic") return [device, mic ? "Micro" : "Débranché"];
  if (!output) return [device, "Débranchée"];
  if (output.stream) return ["Stream", "Dans OBS : CABLE Output"];
  return [device, output.default ? `${role || "Sortie"}, par défaut` : role || "Sortie"];
}

export function Block({ data }: NodeProps<BlockNode>) {
  const { node, app, mic, output, color, run, onGain } = data;
  const [title, detail] = text(data);
  const live = app ?? mic ?? output;
  const isOutput = node.kind === "output";
  return (
    <div className={`w-72 space-y-2 rounded-xl bg-panel p-3 ${live ? "" : "opacity-60"}`}
      style={isOutput ? { borderLeft: `8px solid ${color}` } : undefined}>
      <Handle type={isOutput ? "target" : "source"} position={isOutput ? Position.Left : Position.Right}
        style={isOutput ? { left: -4 } : undefined} />
      <div className="flex items-center gap-3">
        {node.kind === "app" && <AppIcon exe={node.key} running={!!app} />}
        {node.kind === "mic" && <Mic size={26} aria-hidden />}
        {isOutput && (output?.stream ? <Radio size={26} aria-hidden /> : <Headphones size={26} aria-hidden />)}
        <div className="min-w-0 flex-1">
          <p className="truncate font-semibold" title={node.name}>{title}</p>
          <p className="truncate text-xs text-soft">{detail}</p>
        </div>
      </div>
      {live && <Meter peak={"muted" in live && live.muted ? 0 : live.peak} color={isOutput ? color : "var(--color-ink)"} />}
      {app && <Volume label={title} value={app.volume} muted={app.muted}
        onChange={(volume) => run("set_app", { exe: app.exe, volume })}
        onMute={() => run("set_app", { exe: app.exe, muted: !app.muted })} />}
      {output && <Volume label={title} value={output.volume} muted={output.muted} tone={color}
        onChange={(volume) => run("set_output", { id: output.id, volume })}
        onMute={() => run("set_output", { id: output.id, muted: !output.muted })} />}
      {mic && <Volume label={title} value={node.gain} max={2} onChange={(g) => onGain(node.id, g)} />}
      {app?.stuck && <p className="text-xs text-warn">Relance {title} pour qu'elle change de sortie.</p>}
    </div>
  );
}
