import { AppWindow } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { getLive, useIcon, watchLive } from "./api";
import type { Level, State } from "./types";

export function AppIcon({ exe, running, size = 18 }: { exe: string; running: boolean; size?: number }) {
  const icon = useIcon(exe, running);
  return icon
    ? <img src={icon} alt="" width={size} height={size} draggable={false} className={running ? "" : "opacity-40 grayscale"} />
    : <AppWindow size={size} className="shrink-0 text-dim" aria-hidden />;
}

/** -60 dB to 0 dB, like the meters of a mixing desk. */
const percent = (v: number) => (v <= 0.001 ? 0 : Math.min(100, (20 * Math.log10(v) + 60) / 0.6));

/** One channel. Written straight to the page: ten times a second is too much for React. */
export function Meter({ channel, level }: { channel: 0 | 1; level: (s: State) => Level | undefined }) {
  const bar = useRef<HTMLDivElement>(null);
  const read = useRef(level);
  useEffect(() => { read.current = level; }, [level]);
  useEffect(() => {
    let shown = -1;
    const draw = () => {
      const v = Math.round(percent(read.current(getLive())?.[channel] ?? 0));
      if (v !== shown && bar.current) bar.current.style.clipPath = `inset(0 ${100 - v}% 0 0)`;
      shown = v;
    };
    draw();
    return watchLive(draw);
  }, [channel]);
  return (
    <div className="relative h-2 flex-1 overflow-hidden rounded-sm" aria-hidden>
      <div className="meter absolute inset-0 opacity-15" />
      <div ref={bar} className="meter absolute inset-0 transition-[clip-path] duration-100 ease-linear" style={{ clipPath: "inset(0 100% 0 0)" }} />
    </div>
  );
}

type SliderProps = {
  label: string; value: number; min: number; max: number; step: number; def?: number;
  format: (v: number) => string; onChange: (v: number) => void; disabled?: boolean;
};

/** Follows the hand while it moves, not the value coming back from Windows. */
function useDrag(value: number, onChange: (v: number) => void) {
  const [drag, setDrag] = useState<number | null>(null);
  const release = () => setTimeout(() => setDrag(null), 300);
  return {
    shown: drag ?? value,
    input: {
      onChange: (e: React.ChangeEvent<HTMLInputElement>) => { setDrag(+e.target.value); onChange(+e.target.value); },
      onPointerUp: release, onKeyUp: release, onBlur: release,
    },
  };
}

/** Click the number to type a value, double-click the slider to go back to the default. */
export function Slider(p: SliderProps) {
  const { shown, input } = useDrag(p.value, p.onChange);
  const [draft, setDraft] = useState<string | null>(null);
  const commit = () => {
    const v = parseFloat((draft ?? "").replace(",", "."));
    if (!Number.isNaN(v)) p.onChange(Math.min(p.max, Math.max(p.min, v)));
    setDraft(null);
  };
  return (
    <div className="nodrag nopan">
      <div className="flex items-baseline justify-between text-xs text-soft">
        <span>{p.label}</span>
        <input aria-label={`${p.label}, valeur`} value={draft ?? p.format(shown)} disabled={p.disabled}
          onFocus={(e) => { setDraft(String(Math.round(shown * 10) / 10)); requestAnimationFrame(() => e.target?.select()); }}
          onChange={(e) => setDraft(e.target.value)} onBlur={commit}
          onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }}
          className="w-16 rounded bg-transparent text-right font-mono text-[11px] tabular-nums hover:bg-n100 focus:bg-n100" />
      </div>
      <input type="range" aria-label={p.label} min={p.min} max={p.max} step={p.step} value={shown} disabled={p.disabled}
        style={fill(shown, p.min, p.max)}
        onDoubleClick={() => p.def !== undefined && p.onChange(p.def)} {...input} />
    </div>
  );
}

/** The filled part starts at zero when the slider has two sides. */
function fill(v: number, min: number, max: number): React.CSSProperties {
  const at = (x: number) => ((x - min) / (max - min)) * 100;
  const zero = at(min < 0 && max > 0 ? 0 : min);
  return { "--from": `${Math.min(zero, at(v))}%`, "--to": `${Math.max(zero, at(v))}%` } as React.CSSProperties;
}

export function VerticalSlider(p: SliderProps) {
  const { shown, input } = useDrag(p.value, p.onChange);
  return (
    <label className="nodrag nopan flex w-6 flex-col items-center gap-1" title={`${p.label} Hz : ${p.format(shown)}`}>
      <span className="font-mono text-[10px] tabular-nums text-soft">{Math.round(shown)}</span>
      <input type="range" className="vertical" aria-label={`${p.label} Hz`} min={p.min} max={p.max} step={p.step} value={shown}
        onDoubleClick={() => p.def !== undefined && p.onChange(p.def)} {...input} />
      <span className="text-[10px] text-soft">{p.label}</span>
    </label>
  );
}

export const pct = (v: number) => `${Math.round(v)} %`;

export function Problem({ text }: { text: string }) {
  return (
    <p role="alert" className="border-b border-amber-500/20 bg-amber-500/10 px-4 py-2 text-xs text-amber-300">{text}</p>
  );
}

export const clock = (s: number) => {
  const [h, m, r] = [Math.floor(s / 3600), Math.floor(s / 60) % 60, s % 60];
  const two = (n: number) => String(n).padStart(2, "0");
  return h ? `${h}:${two(m)}:${two(r)}` : `${m}:${two(r)}`;
};
