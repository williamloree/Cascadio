import { StrictMode, useCallback, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { FACE, Pad } from "./pad";
import type { PadButton } from "./types";
import "./index.css";

type Button = PadButton & { label: string; on: boolean };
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

  const press = async (b: Button) => {
    setHit(`${b.row}-${b.col}`);
    setTimeout(() => setHit(""), 250);
    try {
      const r = await post("/api/press", { does: b.does, target: b.target });
      setProblem(r.ok ? "" : await why(r));
      if (b.does === "voice" || r.status === 401) void load();
    } catch { setLost(true); }
  };

  if (login) return <Login onDone={load} />;
  return (
    <div className="flex h-dvh touch-manipulation flex-col gap-2 p-[max(0.5rem,env(safe-area-inset-top))_max(0.5rem,env(safe-area-inset-right))_max(0.5rem,env(safe-area-inset-bottom))_max(0.5rem,env(safe-area-inset-left))]">
      {(lost || problem) && <p role="alert" className="rounded-md bg-amber px-4 py-2 text-coal">{lost ? "Le PC ne répond pas, nouvel essai…" : problem}</p>}
      <main className="min-h-0 flex-1">
        {grid?.buttons.length === 0 && <p className="grid h-full place-items-center text-center text-lg text-mute">Compose cet écran sur le PC, dans l'onglet Tablette.</p>}
        {!!grid?.buttons.length && <Pad {...grid} cell={(_, b) => b && (
          <button onClick={() => void press(b)} style={{ background: b.color }} aria-pressed={b.does === "voice" ? b.on : undefined}
            className={`${FACE} text-lg transition-transform ${b.on ? "outline-4 -outline-offset-4 outline-amber" : ""} ${hit === `${b.row}-${b.col}` ? "scale-95 brightness-150" : ""}`}>
            <span className="line-clamp-3 max-w-full break-words">{b.label}</span>
          </button>
        )} />}
      </main>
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
