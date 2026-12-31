import { AppWindow, Check, Smartphone } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { getLive, useIcon, watchLive } from "./api";
import type { Level, State } from "./types";

export function AppIcon({ exe, running, size = 20 }: { exe: string; running: boolean; size?: number }) {
  const icon = useIcon(exe, running);
  return icon
    ? <img src={icon} alt="" width={size} height={size} draggable={false} className={running ? "" : "opacity-40 grayscale"} />
    : <AppWindow size={size} className="shrink-0 opacity-60" aria-hidden />;
}

/** -60 dB to 0 dB. */
const share = (v: number) => (v <= 0.001 ? 0 : Math.min(1, (20 * Math.log10(v) + 60) / 60));

type ReadLevel = (s: State) => Level | undefined;

/** Both channels. Written straight to the page: ten times a second is too much for React. */
export function Levels({ level }: { level: ReadLevel }) {
  const box = useRef<HTMLDivElement>(null);
  const read = useRef(level);
  useEffect(() => { read.current = level; }, [level]);
  useEffect(() => {
    const shown = [-1, -1];
    const draw = () => {
      const now = read.current(getLive()) ?? [0, 0];
      [0, 1].forEach((c) => {
        const v = Math.round(share(now[c]) * 100) / 100;
        const bar = box.current?.children[c] as HTMLElement | undefined;
        if (v !== shown[c] && bar) bar.style.transform = `scaleX(${v})`;
        shown[c] = v;
      });
    };
    draw();
    return watchLive(draw);
  }, []);
  return (
    <div ref={box} className="groove" aria-hidden>
      <div className="level bg-left-ch" style={{ transform: "scaleX(0)" }} />
      <div className="level bg-right-ch" style={{ transform: "scaleX(0)" }} />
    </div>
  );
}

type Control = {
  label: string; value: number; min: number; max: number; step: number; def: number;
  format: (v: number) => string; onChange: (v: number) => void;
};

/** Follows the hand while it moves, not the value coming back from Windows. */
function useDrag(value: number, onChange: (v: number) => void) {
  const [drag, setDrag] = useState<number | null>(null);
  const move = (v: number) => { setDrag(v); onChange(v); };
  const release = () => void setTimeout(() => setDrag(null), 300);
  const input = {
    onChange: (e: React.ChangeEvent<HTMLInputElement>) => move(+e.target.value),
    onPointerUp: release, onKeyUp: release, onBlur: release,
  };
  return { shown: drag ?? value, move, release, input };
}

/** The value, which can be clicked to type another one. */
function Value({ c, shown, className = "" }: { c: Control; shown: number; className?: string }) {
  const [draft, setDraft] = useState<string | null>(null);
  const commit = () => {
    const v = parseFloat((draft ?? "").replace(",", "."));
    if (!Number.isNaN(v)) c.onChange(Math.min(c.max, Math.max(c.min, v)));
    setDraft(null);
  };
  return (
    <input aria-label={`${c.label}, valeur`} title="Clique pour taper une valeur" value={draft ?? c.format(shown)}
      onFocus={(e) => { const t = e.target; setDraft(String(Math.round(shown * 10) / 10)); requestAnimationFrame(() => t.select()); }}
      onChange={(e) => setDraft(e.target.value)} onBlur={commit}
      onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }}
      className={`rounded bg-transparent text-xs ${className}`} />
  );
}

/** Double-click goes back to the default. */
export function Fader({ level, ends, ...c }: Control & { level?: ReadLevel; ends?: [string, string] }) {
  const { shown, input } = useDrag(c.value, c.onChange);
  return (
    <div className="nodrag nopan min-w-0 flex-1">
      <div className="soft flex justify-between text-xs"><span>{c.label}</span><Value c={c} shown={shown} className="w-16 text-right" /></div>
      <div className="fader">
        {level ? <Levels level={level} /> : <div className="groove" />}
        <input type="range" aria-label={c.label} min={c.min} max={c.max} step={c.step} value={shown}
          onDoubleClick={() => c.onChange(c.def)} {...input} />
      </div>
      {ends && <div className="soft flex justify-between text-xs"><span>{ends[0]}</span><span>{ends[1]}</span></div>}
    </div>
  );
}

const TURN = 270;
const arc = (from: number, to: number) => {
  const at = (deg: number) => {
    const a = ((deg - 225) * Math.PI) / 180;
    return `${24 + 20 * Math.cos(a)} ${24 + 20 * Math.sin(a)}`;
  };
  return `M${at(from)}A20 20 0 ${to - from > 180 ? 1 : 0} 1 ${at(to)}`;
};

/** Turned by dragging up or down, or with the arrow keys. */
export function Knob(c: Control) {
  const { shown, move, release, input } = useDrag(c.value, c.onChange);
  const start = useRef({ y: 0, value: 0 });
  const angle = (v: number) => ((v - c.min) / (c.max - c.min)) * TURN;
  const zero = angle(c.min < 0 && c.max > 0 ? 0 : c.min);
  const now = angle(shown);
  const onPointerMove = (e: React.PointerEvent) => {
    if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
    const raw = start.current.value + ((start.current.y - e.clientY) / (e.shiftKey ? 800 : 160)) * (c.max - c.min);
    const v = Math.min(c.max, Math.max(c.min, Math.round(raw / c.step) * c.step));
    move(Math.round(v * 100) / 100);
  };
  return (
    <div className="nodrag nopan flex w-[72px] flex-col items-center text-center">
      <div className="knob relative size-12" title={`${c.label} : glisse vers le haut ou le bas, double-clic pour revenir`}
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          start.current = { y: e.clientY, value: shown };
        }}
        onPointerMove={onPointerMove} onPointerUp={release} onDoubleClick={() => c.onChange(c.def)}>
        <svg viewBox="0 0 48 48" aria-hidden fill="none" strokeWidth="4" strokeLinecap="round">
          <path d={arc(0, TURN)} stroke="var(--groove)" />
          {Math.abs(now - zero) > 1 && <path d={arc(Math.min(zero, now), Math.max(zero, now))} stroke="var(--color-amber)" />}
          <circle cx="24" cy="24" r="14" fill="var(--cap)" />
          <path d="M24 13v7" stroke="var(--color-coal)" strokeWidth="3" transform={`rotate(${now - 135} 24 24)`} />
        </svg>
        <input type="range" aria-label={c.label} min={c.min} max={c.max} step={c.step} value={shown} {...input}
          className="pointer-events-none absolute inset-0 size-full opacity-0" />
      </div>
      <Value c={c} shown={shown} className="w-full text-center" />
      <span className="soft w-full truncate text-xs">{c.label}</span>
    </div>
  );
}

export function Band(c: Control) {
  const { shown, input } = useDrag(c.value, c.onChange);
  return (
    <label className="nodrag nopan flex w-7 flex-col items-center gap-1" title={`${c.label} Hz : ${c.format(shown)}`}>
      <span className="text-[11px]">{Math.round(shown)}</span>
      <input type="range" className="vertical" aria-label={`${c.label} Hz`} min={c.min} max={c.max} step={c.step} value={shown}
        onDoubleClick={() => c.onChange(c.def)} {...input} />
      <span className="soft text-[11px]">{c.label}</span>
    </label>
  );
}

export const percent = { min: 0, max: 100, step: 1, def: 100, format: (v: number) => `${Math.round(v)} %` };

/** Copies what a Deckette button must send to do the same from a phone. */
export function Phone({ name, args }: { name: string; args: string }) {
  const [copied, setCopied] = useState(false);
  const copy = () => void navigator.clipboard.writeText(args).then(() => {
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  });
  return (
    <button className="flex items-center gap-1 rounded p-1 text-xs hover:text-cream" onClick={copy}
      title="Copier les arguments pour un bouton Deckette" aria-label={`Copier ${name} pour Deckette`}>
      {copied ? <><Check size={13} />Copié</> : <Smartphone size={13} />}
    </button>
  );
}

export function PhoneHelp({ children }: { children?: React.ReactNode }) {
  return (
    <details className="text-mute">
      <summary className="cursor-pointer hover:text-cream">Depuis ton téléphone, avec Deckette</summary>
      <ol className="mt-2 list-decimal space-y-1 pl-5">
        <li>Dans Deckette, crée un bouton « Lancer une appli » et choisis cascadio.exe.</li>
        <li>Ici, clique sur le petit téléphone, puis colle dans « Arguments ».</li>
        {children}
      </ol>
    </details>
  );
}

export function Problem({ text }: { text: string }) {
  return <p role="alert" className="bg-amber px-4 py-2 text-sm text-coal">{text}</p>;
}

export const clock = (s: number) => {
  const [h, m, r] = [Math.floor(s / 3600), Math.floor(s / 60) % 60, s % 60];
  const two = (n: number) => String(n).padStart(2, "0");
  return h ? `${h}:${two(m)}:${two(r)}` : `${m}:${two(r)}`;
};
