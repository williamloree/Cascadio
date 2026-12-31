import { Mic, Minus, Music, Plus, Square, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { DEMO, call, run } from "./api";
import { FACE, Pad } from "./pad";
import { COLORS, firstFree, least, move, put, remove, type Place } from "./tablet";
import type { PadButton, Settings, Tablet } from "./types";

type Info = { url: string | null; qr: string | null; code: string; locked: boolean };
type Choice = Pick<PadButton, "does" | "target"> & { label: string };

const DRAG = "application/x-cascadio-pad";
const ICON = { sound: Music, voice: Mic, stop: Square };
const START = { sound: COLORS[0], voice: COLORS[3], stop: COLORS[7] };

/** Draws the tablet's screen, and says how to open it. */
export function TabletPage({ settings }: { settings: Settings }) {
  const [tablet, setTablet] = useState(settings.tablet);
  const [chosen, setChosen] = useState<Place | null>(null);
  const save = (t: Tablet) => {
    setTablet(t);
    run("set_tablet", { tablet: t });
  };

  const sounds = settings.sounds.map((s): Choice => ({ does: "sound", target: s.file, label: s.name }));
  const voices = settings.voices.map((v): Choice => ({ does: "voice", target: v.name, label: v.name }));
  const stop: Choice = { does: "stop", target: "", label: "Tout arrêter" };
  const all = [...sounds, ...voices, stop];
  const same = (a: Choice) => (b: PadButton) => a.does === b.does && a.target === b.target;
  const label = (b: PadButton) => all.find((c) => same(c)(b))?.label;

  const place = ({ does, target }: Choice, at: Place | null) => {
    if (!at) return;
    const old = tablet.buttons.find((b) => b.row === at.row && b.col === at.col);
    save(put(tablet, { ...at, does, target, color: old?.does === does ? old.color : START[does] }));
  };
  const drop = (e: React.DragEvent, at: Place) => {
    const data = e.dataTransfer.getData(DRAG);
    if (!data) return;
    e.preventDefault();
    const what = JSON.parse(data) as Choice | { from: Place };
    if ("from" in what) save(move(tablet, what.from, at));
    else place(what, at);
    setChosen(at);
  };
  const drag = (what: Choice | { from: Place }) => ({
    draggable: true, onDragStart: (e: React.DragEvent) => e.dataTransfer.setData(DRAG, JSON.stringify(what)),
  });

  const list = (title: string, choices: Choice[], empty = "") => (
    <section className="space-y-1.5">
      <h3 className="text-mute">{title}</h3>
      {!choices.length && <p>{empty}</p>}
      {choices.map((c) => {
        const Icon = ICON[c.does];
        return (
          <button key={c.target} {...drag(c)} onClick={() => place(c, chosen ?? firstFree(tablet))} title={`${c.label} : clique ou glisse sur l'écran`}
            className="flex h-8 w-full cursor-grab items-center gap-2 rounded-md bg-desk2 px-2.5 text-left hover:bg-desk3">
            <Icon size={14} className="shrink-0" aria-hidden /><span className="truncate">{c.label}</span>
            {tablet.buttons.some(same(c)) && <span className="ml-auto text-xs text-mute">placé</span>}
          </button>
        );
      })}
    </section>
  );

  const low = least(tablet);
  const size = (key: "rows" | "cols", name: string) => (
    <div className="flex items-center gap-1">
      <span className="text-mute">{name}</span>
      <button className="icon-button" aria-label={`Moins de ${name.toLowerCase()}`} disabled={tablet[key] <= low[key]}
        title={tablet[key] <= low[key] ? "Un bouton occupe la dernière place" : undefined}
        onClick={() => { setChosen(null); save({ ...tablet, [key]: tablet[key] - 1 }); }}><Minus size={15} /></button>
      <span className="w-4 text-center">{tablet[key]}</span>
      <button className="icon-button" aria-label={`Plus de ${name.toLowerCase()}`} disabled={tablet[key] >= 8}
        onClick={() => save({ ...tablet, [key]: tablet[key] + 1 })}><Plus size={15} /></button>
    </div>
  );
  const current = chosen && tablet.buttons.find((b) => b.row === chosen.row && b.col === chosen.col);

  return (
    <div className="flex min-h-0 flex-1 text-sm">
      <aside aria-label="À placer" className="w-56 shrink-0 space-y-4 overflow-y-auto bg-well p-3">
        {list("Commande", [stop])}
        {list("Sons", sounds, "Ajoute d'abord des sons dans l'onglet Soundboard.")}
        {list("Voix", voices)}
      </aside>

      <main className="flex min-w-0 flex-1 flex-col gap-3 p-4">
        <div className="flex flex-wrap items-center gap-x-6 gap-y-1">
          <h2 className="mr-auto text-lg">Écran de la tablette</h2>
          {size("rows", "Lignes")}{size("cols", "Colonnes")}
        </div>
        <div className="min-h-0 flex-1 rounded-2xl border-8 border-well bg-black/40 p-2">
          <Pad {...tablet} cell={(at, b) => {
            const on = chosen?.row === at.row && chosen.col === at.col;
            const text = b && label(b);
            const Icon = b && ICON[b.does];
            return (
              <button {...(b ? drag({ from: at }) : {})} aria-pressed={on} aria-label={`${text ?? "Vide"}, ligne ${at.row + 1}, colonne ${at.col + 1}`}
                onClick={() => setChosen(on ? null : at)} onDragOver={(e) => e.preventDefault()} onDrop={(e) => drop(e, at)}
                style={{ background: text ? b?.color : undefined }}
                className={`${FACE} ${text ? "" : "border border-dashed border-desk3"} ${on ? "outline-3 outline-amber" : ""}`}>
                {text && Icon ? <span className="grid max-w-full justify-items-center gap-1"><Icon size={18} aria-hidden /><span className="line-clamp-2 max-w-full break-words">{text}</span></span>
                  : <Plus size={16} className="text-mute" aria-hidden />}
              </button>
            );
          }} />
        </div>
        <div className="flex h-9 items-center gap-2">
          {current ? (
            <>
              {COLORS.map((color) => (
                <button key={color} aria-label={`Couleur ${COLORS.indexOf(color) + 1}`} aria-pressed={current.color === color} style={{ background: color }}
                  onClick={() => save(put(tablet, { ...current, color }))}
                  className={`size-7 rounded-md ${current.color === color ? "outline-2 outline-offset-2 outline-amber" : ""}`} />
              ))}
              <button className="button ml-auto" onClick={() => { save(remove(tablet, current)); setChosen(null); }}><Trash2 size={14} />Retirer</button>
            </>
          ) : <p className="text-mute">{chosen ? "Choisis à gauche ce que fait ce bouton." : "Clique sur une case, puis sur un son ou une voix. Glisse un bouton pour le déplacer."}</p>}
        </div>
      </main>

      <Access on={tablet.on} onChange={(on) => save({ ...tablet, on })} />
    </div>
  );
}

function Access({ on, onChange }: { on: boolean; onChange: (on: boolean) => void }) {
  const [info, setInfo] = useState<Info | null>(DEMO ? { url: "http://192.168.1.42:4680", qr: null, code: "12345", locked: false } : null);
  useEffect(() => {
    if (DEMO) return;
    const read = () => void call<Info>("tablet_info").then(setInfo, () => {});
    read();
    // The network can change, and a lock can come at any time.
    const timer = setInterval(read, 2000);
    return () => clearInterval(timer);
  }, [on]);
  const renew = () => void call("renew_tablet_code").then(() => call<Info>("tablet_info")).then((i) => i && setInfo(i), () => {});
  return (
    <aside aria-label="Connexion" className="w-64 shrink-0 space-y-3 overflow-y-auto bg-well p-3">
      <label className="flex cursor-pointer items-center gap-2.5 text-base">
        <input type="checkbox" checked={on} onChange={(e) => onChange(e.target.checked)} className="size-5 accent-amber" />
        Ouvrir la page tablette
      </label>
      {!on && <p className="text-mute">Ta tablette ou ton téléphone affichera cet écran dans son navigateur, sur le même Wi-Fi. Rien à installer.</p>}
      {on && info && !info.url && <p role="alert" className="rounded-md bg-amber p-3 text-coal">La page n'est pas ouverte : vérifie que ce PC est connecté au réseau, puis décoche et recoche la case.</p>}
      {on && info?.url && (
        <>
          {info.qr && <img src={`data:image/svg+xml,${encodeURIComponent(info.qr)}`} alt="QR code de la page tablette" className="w-full rounded-lg" />}
          <p className="text-mute">Scanne le code, ou tape cette adresse :</p>
          <p className="select-text break-all rounded-md bg-desk2 p-2.5 text-base">{info.url}</p>
          <p className="flex items-baseline justify-between text-mute">Code d'accès <span className="select-text text-2xl tracking-widest text-cream">{info.code}</span></p>
          {info.locked && <p role="alert" className="rounded-md bg-amber p-3 text-coal">Trop de codes faux ont été essayés. Demande un nouveau code pour connecter un appareil.</p>}
          <button className="button w-full" onClick={renew} title="Tous les appareils devront taper le nouveau code">Nouveau code</button>
          <p className="text-xs text-mute">La première fois, Windows demande une autorisation : accepte pour les réseaux privés.
            Garde cette page pour ton réseau à la maison.</p>
        </>
      )}
    </aside>
  );
}
