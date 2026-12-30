import { AppWindow, Volume2, VolumeX } from "lucide-react";
import { useState } from "react";
import { useIcon } from "./api";

export function AppIcon({ exe, running, size = 28 }: { exe: string; running: boolean; size?: number }) {
  const icon = useIcon(exe, running);
  return icon
    ? <img src={icon} alt="" width={size} height={size} className={running ? "" : "opacity-40 grayscale"} />
    : <AppWindow size={size} className="text-soft" aria-hidden />;
}

/** The bar moves on a square root scale: quiet sound stays visible. */
export function Meter({ peak, color }: { peak: number; color: string }) {
  return (
    <div className="h-1 overflow-hidden rounded-full bg-edge" aria-hidden>
      <div className="h-full origin-left transition-transform duration-100"
        style={{ background: color, transform: `scaleX(${Math.min(1, Math.sqrt(peak))})` }} />
    </div>
  );
}

export function Volume(p: {
  label: string; value: number; max?: number; tone?: string; muted?: boolean;
  onChange: (v: number) => void; onMute?: () => void;
}) {
  const max = p.max ?? 1;
  // While dragging, the thumb follows the mouse and not the value coming back from Windows.
  const [drag, setDrag] = useState<number | null>(null);
  const value = drag ?? p.value;
  const Icon = p.muted ? VolumeX : Volume2;
  return (
    <div className="nodrag flex items-center gap-2">
      {p.onMute && (
        <button onClick={p.onMute} aria-pressed={p.muted} aria-label={`Couper ${p.label}`}
          className={`rounded p-1 hover:bg-edge ${p.muted ? "text-warn" : "text-soft"}`}>
          <Icon size={16} />
        </button>
      )}
      <input type="range" min={0} max={max} step={0.01} value={value} aria-label={`Volume de ${p.label}`}
        className="min-w-0 flex-1"
        style={{ "--level": `${(value / max) * 100}%`, "--tone": p.muted ? "#5b6472" : p.tone } as React.CSSProperties}
        onChange={(e) => { setDrag(+e.target.value); p.onChange(+e.target.value); }}
        onPointerUp={() => setTimeout(() => setDrag(null), 300)}
        onKeyUp={() => setTimeout(() => setDrag(null), 300)} />
      <span className="w-9 text-right text-xs tabular-nums text-soft">{Math.round(value * 100)} %</span>
    </div>
  );
}

export function Problem({ text }: { text: string }) {
  return <p role="alert" className="bg-warn px-4 py-2 text-sm text-ground">{text}</p>;
}
