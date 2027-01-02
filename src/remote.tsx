import { StrictMode, useCallback, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { Face, Pad, face } from "./pad";
import { splitName } from "./graph";
import { LEVEL, PERCENT, ink, levelText } from "./tablet";
import type { PadButton } from "./types";
import "./index.css";

/** `level`: only a volume, in dB. `percent`: the one of a device. `switch`, `from`: a switch, and the source it lets through. */
type Button = PadButton & { label: string; on: boolean; level?: number | null; percent?: number | null; switch?: boolean; from?: string | null };
type Grid = { rows: number; cols: number; buttons: Button[] };

const post = (url: string, body: unknown) =>
  fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
const why = async (r: Response) => ((await r.json().catch(() => ({}))) as { error?: string }).error ?? "Erreur";

/** The page opened on the tablet. */
function Remote() {
  const [grid, setGrid] = useState<Grid | null>(null);
  const [login, setLogin] = useState(false);
  const [lost, setLost] = useState(false);
  const [problem, setProblem] = useState("");
  const [hit, setHit] = useState("");

  const load = useCallback(async () => {
    try {
      const r = await fetch("/api/grid");
      setLost(false);
      setLogin(r.status === 401);
      if (r.ok) setGrid((await r.json()) as Grid);
    } catch { setLost(true); }
  }, []);
  // What changes on the PC shows up here, and so does a PC that comes back.
  useEffect(() => {
    const read = () => { if (document.visibilityState === "visible") void load(); };
    read();
    const timer = setInterval(read, 2000);
    document.addEventListener("visibilitychange", read);
    return () => { clearInterval(timer); document.removeEventListener("visibilitychange", read); };
  }, [load]);

  const slide = async (b: Button, value: number) => {
    try {
      const r = await post("/api/press", { does: b.does, target: b.target, value });
      setProblem(r.ok ? "" : await why(r));
    } catch { setLost(true); }
  };
  const press = async (b: Button) => {
    setHit(`${b.row}-${b.col}`);
    setTimeout(() => setHit(""), 250);
    try {
      const r = await post("/api/press", { does: b.does, target: b.target });
      setProblem(r.ok ? "" : await why(r));
      if (b.does === "voice" || b.does === "block" || b.does === "mute" || r.status === 401) void load();
    } catch { setLost(true); }
  };

  if (login) return <Login onDone={load} />;
  return (
    <div className="flex h-dvh touch-manipulation flex-col gap-2 p-[max(0.5rem,env(safe-area-inset-top))_max(0.5rem,env(safe-area-inset-right))_max(0.5rem,env(safe-area-inset-bottom))_max(0.5rem,env(safe-area-inset-left))]">
      {(lost || problem) && <p role="alert" className="rounded-md bg-amber px-4 py-2 text-coal">{lost ? "Le PC ne répond pas, nouvel essai…" : problem}</p>}
      <main className="min-h-0 flex-1">
        {grid?.buttons.length === 0 && <p className="grid h-full place-items-center text-center text-lg text-mute">Compose cet écran sur le PC, dans l'onglet Tablette.</p>}
        {!!grid?.buttons.length && <Pad {...grid} cell={(_, b) => b && (b.level != null ? <Slider b={b} name={b.label} level={b.level} range={LEVEL} text={levelText} onSlide={slide} /> :
          b.percent != null ? <Slider b={b} name={splitName(b.label)[0]} level={b.percent} range={PERCENT} text={(v) => `${Math.round(v)} %${b.on ? ", coupé" : ""}`} onSlide={slide} /> :
          <button onClick={() => void press(b)} aria-pressed={b.does === "voice" || b.does === "mute" || (b.does === "block" && !b.switch) ? b.on : undefined}
            {...face(b.color, `text-lg transition-transform ${b.on && !b.switch ? "ring-4 ring-amber" : ""} ${b.does === "block" && !b.on ? "opacity-50" : ""} ${hit === `${b.row}-${b.col}` ? "scale-95 brightness-150" : ""}`)}>
            <Face src={b.image && `/api/image/${b.image}`} label={b.does === "mute" ? `${splitName(b.label)[0]} : ${b.on ? "coupé" : "actif"}` : b.switch ? `${b.label} : ${b.from ? splitName(b.from)[0] : "rien"}` : b.label} />
          </button>
        )} />}
      </main>
    </div>
  );
}

/** The whole card is the slider. */
function Slider({ b, name, level, range, text, onSlide }: {
  b: Button; name: string; level: number; range: { min: number; max: number }; text: (v: number) => string; onSlide: (b: Button, v: number) => Promise<void>;
}) {
  // Follows the finger, then the PC again.
  const [held, setHeld] = useState<number | null>(null);
  const queue = useRef<{ next: number | null; busy: boolean; timer: number }>({ next: null, busy: false, timer: 0 });
  const change = async (v: number) => {
    const q = queue.current;
    setHeld(v);
    clearTimeout(q.timer);
    q.timer = window.setTimeout(() => setHeld(null), 2500);
    q.next = v;
    if (q.busy) return;
    q.busy = true;
    // One at a time: the last position always arrives, and last.
    while (q.next !== null) {
      const value = q.next;
      q.next = null;
      await onSlide(b, value);
    }
    q.busy = false;
  };
  const shown = Math.min(range.max, held ?? level);
  return (
    <div {...face(b.color, "text-lg focus-within:outline-4 focus-within:outline-amber")}>
      {b.image && <img src={`/api/image/${b.image}`} alt="" className="absolute inset-0 size-full object-cover" />}
      <div className="absolute inset-y-0 left-0 bg-black/35" style={{ width: `${((shown - range.min) / (range.max - range.min)) * 100}%` }} />
      <span className={`relative grid max-w-full gap-1 ${b.image ? "rounded bg-black/65 px-2 py-1" : ""}`} style={{ color: b.image ? "#ffffff" : ink(b.color) }}>
        <span className="line-clamp-2 break-words">{name}</span><span className="text-base">{text(held ?? level)}</span>
      </span>
      <input type="range" aria-label={name} aria-valuetext={text(held ?? level)} min={range.min} max={range.max} step={1} value={shown}
        onChange={(e) => void change(+e.target.value)} className="absolute inset-0 !m-0 size-full touch-none opacity-0" />
    </div>
  );
}

function Login({ onDone }: { onDone: () => Promise<void> }) {
  const [code, setCode] = useState("");
  const [problem, setProblem] = useState("");
  const send = useCallback(async (c: string) => {
    try {
      const r = await post("/api/login", { code: c });
      if (r.ok) return await onDone();
      setProblem(await why(r));
      setCode("");
    } catch { setProblem("Le PC ne répond pas."); }
  }, [onDone]);
  // The QR code brings the code after #. Once only: an old one must not be tried again and again.
  useEffect(() => {
    const given = location.hash.slice(1);
    if (!given) return;
    history.replaceState(null, "", "/");
    // eslint-disable-next-line react-hooks/set-state-in-effect
    void send(given);
  }, [send]);
  return (
    <form onSubmit={(e) => { e.preventDefault(); void send(code); }} className="mx-auto flex h-dvh max-w-xs flex-col justify-center gap-4 p-6 text-center">
      <h1 className="text-2xl">Cascadio</h1>
      <label htmlFor="code">Code affiché sur le PC, onglet Tablette</label>
      <input id="code" inputMode="numeric" autoComplete="off" maxLength={5} value={code} autoFocus
        onChange={(e) => setCode(e.target.value.replace(/\D/g, ""))} className="rounded-lg bg-well p-4 text-center text-3xl tracking-[0.4em]" />
      <button className="button main !h-14 !text-lg" disabled={code.length !== 5}>Entrer</button>
      <p role="alert" className="min-h-6 text-amber">{problem}</p>
    </form>
  );
}

createRoot(document.getElementById("root")!).render(<StrictMode><Remote /></StrictMode>);
