import { getCurrentWindow } from "@tauri-apps/api/window";
import { Archive, ArchiveRestore, FolderOpen, Keyboard, Menu, Minus, Music, Plus, RefreshCw, Speech, Square, Tablet, Trash2, X } from "lucide-react";
import { useEffect, useState } from "react";
import { DEMO, call, run, useLive, type useCascadio } from "./api";
import { clock } from "./parts";
import type { Settings } from "./types";

type Props = Pick<ReturnType<typeof useCascadio>, "setEnabled" | "profile"> & { settings: Settings; panel: Panel; setPanel: (p: Panel) => void; onKeys: () => void };
export type Panel = "" | "sounds" | "voice" | "tablet";

export function TopBar({ settings, setEnabled, profile, panel, setPanel, onKeys }: Props) {
  return (
    <header data-tauri-drag-region className="flex h-13 shrink-0 items-center gap-4 pl-4 pr-2">
      <Logo />
      <Profiles settings={settings} profile={profile} />
      <Readout enabled={settings.enabled} />
      <div className="flex shrink-0 gap-2">
        {([["sounds", "Soundboard", Music], ["voice", "Voix", Speech], ["tablet", "Tablette", Tablet]] as const).map(([id, label, Icon]) => (
          <button key={id} aria-pressed={panel === id} aria-label={label} title={label} onClick={() => setPanel(panel === id ? "" : id)}
            className={`button ${panel === id ? "main" : ""}`}><Icon size={15} /><span className="max-[1280px]:hidden">{label}</span></button>
        ))}
      </div>
      <Power on={settings.enabled} onChange={setEnabled} />
      <div className="flex">
        <AppMenu version={settings.version} onKeys={onKeys} />
        <WindowButtons />
      </div>
    </header>
  );
}

export function Logo() {
  return (
    <h1 className="pointer-events-none flex shrink-0 items-center gap-2 text-lg">
      <svg viewBox="0 0 24 24" width="26" height="26" aria-hidden fill="none" strokeWidth="2.6" strokeLinecap="round">
        <path d="M4 8c8 0 8 8 16 8" stroke="var(--color-left-ch)" /><path d="M4 16c8 0 8-8 16-8" stroke="var(--color-right-ch)" />
      </svg>
      Cascadio
    </h1>
  );
}

export function Power({ on, onChange }: { on: boolean; onChange: (on: boolean) => void }) {
  return (
    <button role="switch" aria-checked={on} onClick={() => onChange(!on)} title={on ? "Tout rendre à Windows" : "Appliquer le schéma"}
      className="flex shrink-0 items-center gap-2.5 text-sm">
      <span className="w-[70px] whitespace-nowrap text-right">{on ? "En marche" : "Arrêté"}</span>
      <span className={`flex h-7 w-12 items-center rounded-md p-1 transition-colors ${on ? "bg-amber" : "bg-well"}`}>
        <span className={`h-5 w-5 rounded-[3px] transition-transform ${on ? "translate-x-5 bg-coal" : "bg-mute"}`} />
      </span>
    </button>
  );
}

function Readout({ enabled }: { enabled: boolean }) {
  const m = useLive((s) => ({ ...s.metrics, cpu: Math.round(s.metrics.cpu * 10) / 10 }));
  const cells: [string, string, string, string?][] = [
    ["durée", enabled ? clock(m.uptime) : "–", "Temps depuis la mise en marche", "max-[1180px]:hidden"],
    ["retard", `${m.latency} ms`, m.latency
      ? "Retard ajouté aux sons copiés ou transformés. Une application reliée directement à une sortie n'en a aucun."
      : "Aucun retard : Windows joue chaque application directement sur sa sortie."],
    ["pertes", String(m.lost), "Petites coupures dans les sons copiés, depuis le lancement"],
    ["qualité", "48 kHz", "48 000 mesures du son par seconde", "max-[1100px]:hidden"],
    ["processeur", `${m.cpu.toLocaleString("fr-FR")} %`, "Part du processeur utilisée, fenêtre comprise"],
  ];
  return (
    <dl className="flex h-9 shrink-0 items-center gap-5 rounded-md bg-well px-4 text-sm">
      {cells.map(([label, value, help, hide = ""]) => (
        <div key={label} title={help} className={`flex items-baseline gap-1.5 ${hide}`}>
          <dt className="text-xs text-mute">{label}</dt>
          <dd className={label === "pertes" && m.lost ? "text-amber" : ""}>{value}</dd>
        </div>
      ))}
    </dl>
  );
}

const TAB = "h-8 shrink-0 rounded-md px-3 text-sm";

/** One tab per setup. The open one is a field: click it to rename it. */
function Profiles({ settings, profile }: { settings: Settings; profile: Props["profile"] }) {
  const [name, setName] = useState<string | null>(null);
  const rename = () => {
    if (name?.trim() && name.trim() !== settings.profile) profile("rename_profile", name);
    setName(null);
  };
  const create = () => {
    const used = [settings.profile, ...settings.profiles];
    let i = used.length + 1;
    while (used.includes(`Schéma ${i}`)) i++;
    profile("open_profile", `Schéma ${i}`);
  };
  // In a fixed order: a tab must not move when it is opened.
  const all = [settings.profile, ...settings.profiles].sort((a, b) => a.localeCompare(b, "fr"));
  return (
    <nav data-tauri-drag-region aria-label="Schémas" className="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto [scrollbar-width:none]">
      {all.map((p) => p === settings.profile
        ? <input key="open" aria-label="Nom du schéma ouvert" title="Clique pour renommer" maxLength={40} value={name ?? p}
            onChange={(e) => setName(e.target.value)} onBlur={rename} onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }}
            className={`${TAB} max-w-44 bg-desk3 field-sizing-content`} />
        : (
          <span key={p} className="group flex shrink-0 items-center rounded-md text-mute focus-within:bg-desk2 hover:bg-desk2">
            <button className={`${TAB} max-w-44 truncate hover:text-cream`} onClick={() => profile("open_profile", p)}>{p}</button>
            <Remove name={p} onConfirm={() => profile("delete_profile", p)} />
          </span>
        ))}
      <button className="icon-button" onClick={create} aria-label="Nouveau schéma" title="Nouveau schéma"><Plus size={16} /></button>
    </nav>
  );
}

/** Deleting asks for a second click, without a dialog. */
export function Remove({ name, onConfirm }: { name: string; onConfirm: () => void }) {
  const [sure, setSure] = useState(false);
  return sure
    ? <button autoFocus className="mr-1 rounded bg-amber px-2 py-0.5 text-xs text-coal" onClick={onConfirm} onBlur={() => setSure(false)}>Supprimer ?</button>
    : <button className="mr-1 hidden rounded p-1 hover:text-cream group-focus-within:block group-hover:block" aria-label={`Supprimer ${name}`}
        onClick={() => setSure(true)}><Trash2 size={13} /></button>;
}

function AppMenu({ version, onKeys }: { version: string; onKeys: () => void }) {
  const [auto, setAuto] = useState(false);
  useEffect(() => { void call<boolean>("get_autostart").then((v) => setAuto(!!v)); }, []);
  return (
    <>
      <button className="icon-button" popoverTarget="menu" aria-label="Menu" title="Menu"><Menu size={17} /></button>
      <div id="menu" popover="auto" className="menu">
        <label className="menu-item cursor-pointer">
          <input type="checkbox" checked={auto} className="size-4 accent-coal"
            onChange={(e) => { const on = e.target.checked; call("set_autostart", { on }).then(() => setAuto(on), () => {}); }} />
          Lancer avec Windows
        </label>
        <button className="menu-item" onClick={() => run("open_recordings")}><FolderOpen size={16} />Ouvrir les enregistrements</button>
        <button className="menu-item" popoverTarget="menu" popoverTargetAction="hide" onClick={onKeys}><Keyboard size={16} />Raccourcis clavier</button>
        <Backup />
        <UpdateButton />
        <p className="px-3 py-2 text-xs text-coal2">Version {version}, mises à jour automatiques</p>
      </div>
    </>
  );
}

function Backup() {
  const [said, setSaid] = useState("");
  const wait = (job: Promise<string>) => { setSaid(""); job.then(setSaid, (e) => setSaid(String(e))); };
  return (
    <>
      <button className="menu-item" title="Schémas, voix, sons, tablette et raccourcis, dans un seul fichier"
        onClick={() => wait(call<boolean>("export_backup").then((done) => (done ? "Sauvegarde enregistrée." : "")))}><Archive size={16} />Tout sauvegarder</button>
      <button className="menu-item" title="Remplace tous les réglages actuels, qui sont gardés dans un fichier à part"
        onClick={() => wait(call<string | null>("restore_backup").then((kept) => (kept ? `Sauvegarde restaurée. Tes anciens réglages : ${kept}` : "")))}>
        <ArchiveRestore size={16} />Restaurer (remplace tout)</button>
      <p role="status" className="max-w-60 break-words px-3 text-xs empty:hidden">{said}</p>
    </>
  );
}

function UpdateButton() {
  const [busy, setBusy] = useState(false);
  const [ready, setReady] = useState("");
  const [said, setSaid] = useState("");
  const check = () => {
    setBusy(true);
    setSaid("Recherche…");
    call<string | null>("check_update")
      .then((tag) => { setReady(tag ?? ""); setSaid(tag ? `Version ${tag.replace("v", "")} installée.` : "Tu as la dernière version."); },
        (e) => setSaid(String(e)))
      .finally(() => setBusy(false));
  };
  return (
    <>
      {ready
        ? <button className="menu-item !bg-amber" onClick={() => run("restart")}><RefreshCw size={16} />Redémarrer pour l'utiliser</button>
        : <button className="menu-item" disabled={busy} onClick={check}><RefreshCw size={16} />Chercher une mise à jour</button>}
      <p role="status" className="max-w-60 px-3 text-xs empty:hidden">{said}</p>
    </>
  );
}

function WindowButtons() {
  const win = DEMO ? null : getCurrentWindow();
  return (
    <>
      <button className="icon-button" aria-label="Réduire" onClick={() => win?.minimize()}><Minus size={16} /></button>
      <button className="icon-button" aria-label="Agrandir" onClick={() => win?.toggleMaximize()}><Square size={12} /></button>
      <button className="icon-button hover:!bg-red-600 hover:!text-white" aria-label="Fermer" title="Fermer (reste près de l'horloge)"
        onClick={() => win?.close()}><X size={17} /></button>
    </>
  );
}
