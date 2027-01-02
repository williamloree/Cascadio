import { ImagePlus, ImageOff, Mic, Minus, Music, Plus, SlidersHorizontal, Square, Trash2, Volume2, VolumeX, type LucideIcon } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { DEMO, call, run, useLive } from "./api";
import { effect } from "./effects";
import { splitName } from "./graph";
import { Face, Pad, face } from "./pad";
import { COLORS, firstFree, least, move, put, remove, type Place } from "./tablet";
import type { PadButton, Settings, Tablet } from "./types";

type Info = { url: string | null; qr: string | null; code: string; locked: boolean };
type Choice = Pick<PadButton, "does" | "target"> & { label: string; icon?: LucideIcon };

const DRAG = "application/x-cascadio-pad";
const ICON = { sound: Music, voice: Mic, stop: Square, block: SlidersHorizontal, volume: Volume2, mute: VolumeX };
const START = { sound: COLORS[0], voice: COLORS[3], stop: COLORS[7], block: COLORS[6], volume: COLORS[4], mute: COLORS[5] };

const SIDE = 400;
const pictures = new Map<string, Promise<string | null>>();

/** Small, in one format, and without what the photo says about where it was taken. */
async function shrink(file: File): Promise<Blob> {
  const photo = await createImageBitmap(file);
  const scale = Math.min(1, SIDE / Math.max(photo.width, photo.height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(photo.width * scale));
  canvas.height = Math.max(1, Math.round(photo.height * scale));
  canvas.getContext("2d")!.drawImage(photo, 0, 0, canvas.width, canvas.height);
  return new Promise((done, fail) => canvas.toBlob((b) => (b ? done(b) : fail(new Error())), "image/webp", 0.85));
}

function Picture({ name, ...p }: { name?: string | null; label: string; icon: React.ReactNode }) {
  const [src, setSrc] = useState<{ name: string; data: string | null }>();
  useEffect(() => {
    if (!name) return;
    let current = true;
    if (!pictures.has(name)) pictures.set(name, call<string | null>("get_image", { name }).catch(() => null));
    void pictures.get(name)!.then((data) => current && setSrc({ name, data: data ?? null }));
    return () => { current = false; };
  }, [name]);
  return <Face {...p} src={src && src.name === name ? src.data : null} />;
}

/** Draws the tablet's screen, and says how to open it. */
export function TabletPage({ settings }: { settings: Settings }) {
  const [tablet, setTablet] = useState(settings.tablet);
  const [chosen, setChosen] = useState<Place | null>(null);
  const [problem, setProblem] = useState("");
  const latest = useRef(tablet);
  const timer = useRef(0);
  /** `wait`: a colour being picked changes many times a second. */
  const save = (t: Tablet, wait = 0) => {
    latest.current = t;
    setTablet(t);
    setProblem("");
    clearTimeout(timer.current);
    if (wait) timer.current = window.setTimeout(() => run("set_tablet", { tablet: t }), wait);
    else run("set_tablet", { tablet: t });
  };
  const addPicture = async (file: File, at: Place) => {
    try {
      const photo = await shrink(file);
      const image = await call<string>("add_image", { data: [...new Uint8Array(await photo.arrayBuffer())] }) ?? URL.createObjectURL(photo);
      if (DEMO) pictures.set(image, Promise.resolve(image));
      // The grid may have changed meanwhile.
      const b = latest.current.buttons.find((x) => x.row === at.row && x.col === at.col);
      if (b) save(put(latest.current, { ...b, image }));
    } catch { setProblem("Cette image n'a pas pu être lue. Essaie en JPG ou en PNG."); }
  };

  const sounds = settings.sounds.map((s): Choice => ({ does: "sound", target: s.file, label: s.name }));
  const voices = settings.voices.map((v): Choice => ({ does: "voice", target: v.name, label: v.name }));
  const stop: Choice = { does: "stop", target: "", label: "Tout arrêter" };
  const blocks = settings.graph.nodes.filter((n) => effect(n.kind))
    .map((n): Choice => ({ does: "block", target: n.id, label: n.name, icon: effect(n.kind)!.icon }));
  const devices = useLive((s) => [...s.outputs, ...s.mics].map((d) => ({ id: d.id, name: splitName(d.name)[0] })))
    .flatMap((d): Choice[] => [{ does: "volume", target: d.id, label: `Volume : ${d.name}` }, { does: "mute", target: d.id, label: `Couper : ${d.name}` }]);
  const all = [...sounds, ...voices, stop, ...blocks, ...devices];
  const same = (a: Choice) => (b: PadButton) => a.does === b.does && a.target === b.target;
  const known = (b: PadButton) => all.find((c) => same(c)(b));
  const label = (b: PadButton) => known(b)?.label ?? (b.does === "block" ? "Absent de ce schéma" : b.does === "volume" || b.does === "mute" ? "Débranché" : undefined);

  const place = ({ does, target }: Choice, at: Place | null) => {
    if (!at) return;
    const old = tablet.buttons.find((b) => b.row === at.row && b.col === at.col);
    save(put(tablet, { ...at, does, target, color: old?.does === does ? old.color : START[does], image: null }));
  };
  const drop = (e: React.DragEvent, at: Place) => {
    const photo = e.dataTransfer.files[0];
    if (photo) {
      e.preventDefault();
      setChosen(at);
      if (tablet.buttons.some((b) => b.row === at.row && b.col === at.col)) void addPicture(photo, at);
      else setProblem("Mets d'abord un son ou une voix dans cette case, puis dépose l'image.");
      return;
    }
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
        const Icon = c.icon ?? ICON[c.does];
        return (
          <button key={c.does + c.target} {...drag(c)} onClick={() => place(c, chosen ?? firstFree(tablet))} title={`${c.label} : clique ou glisse sur l'écran`}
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
        {list("Blocs du schéma", blocks, "Pose un volume ou un effet sur la table, il apparaîtra ici.")}
        {list("Sorties et micros", devices, "Aucun appareil audio branché.")}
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
            const Icon = b && (known(b)?.icon ?? ICON[b.does]);
            return (
              <button {...(b ? drag({ from: at }) : {})} aria-pressed={on} aria-label={`${text ?? "Vide"}, ligne ${at.row + 1}, colonne ${at.col + 1}`}
                onClick={() => setChosen(on ? null : at)} onDragOver={(e) => e.preventDefault()} onDrop={(e) => drop(e, at)}
                {...face(text && b ? b.color : "#0e2424", `${text ? "" : "border border-dashed border-desk3"} ${on ? "outline-3 outline-amber" : ""}`)}>
                {text && Icon ? <Picture name={b.image} label={text} icon={<Icon size={18} aria-hidden />} />
                  : <Plus size={16} className="text-mute" aria-hidden />}
              </button>
            );
          }} />
        </div>
        {problem && <p role="alert" className="rounded-md bg-amber px-3 py-2 text-coal">{problem}</p>}
        <div className="flex min-h-9 flex-wrap items-center gap-2">
          {current ? (
            <>
              {COLORS.map((color) => (
                <button key={color} aria-label={`Couleur ${COLORS.indexOf(color) + 1}`} aria-pressed={current.color === color} style={{ background: color }}
                  onClick={() => save(put(tablet, { ...current, color }))}
                  className={`size-7 rounded-md ${current.color === color ? "outline-2 outline-offset-2 outline-amber" : ""}`} />
              ))}
              <label title="Une autre couleur" className={`relative grid size-7 cursor-pointer place-items-center rounded-md focus-within:outline-2 focus-within:outline-amber ${COLORS.includes(current.color) ? "" : "outline-2 outline-offset-2 outline-amber"}`}
                style={{ background: "conic-gradient(red, yellow, lime, aqua, blue, magenta, red)" }}>
                <input type="color" aria-label="Une autre couleur" value={current.color} className="absolute inset-0 size-full cursor-pointer opacity-0"
                  onChange={(e) => save(put(tablet, { ...current, color: e.target.value }), 150)} />
              </label>
              <label className="button relative ml-auto cursor-pointer focus-within:outline-2 focus-within:outline-amber"><ImagePlus size={14} />Image
                <input type="file" accept="image/*" aria-label="Choisir une image" className="absolute inset-0 size-full cursor-pointer opacity-0 file:cursor-pointer"
                  onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ""; if (f) void addPicture(f, current); }} />
              </label>
              {current.image && <button className="icon-button" title="Enlever l'image" aria-label="Enlever l'image" onClick={() => save(put(tablet, { ...current, image: null }))}><ImageOff size={15} /></button>}
              <button className="button" onClick={() => { save(remove(tablet, current)); setChosen(null); }}><Trash2 size={14} />Retirer</button>
            </>
          ) : <p className="text-mute">{chosen ? "Choisis à gauche ce que fait ce bouton." : "Clique sur une case, puis sur un son ou une voix. Glisse un bouton pour le déplacer, ou une photo dessus pour l'illustrer."}</p>}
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
