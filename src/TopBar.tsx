import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Activity, Check, ChevronDown, Cpu, Gauge, Menu, Minus, Redo2, Square, Trash2, TriangleAlert, Undo2, X, type LucideIcon,
} from "lucide-react";
import { useEffect, useState } from "react";
import { DEMO, call, run, useLive, type usePatchou } from "./api";
import { clock } from "./parts";
import type { Settings } from "./types";

type Props = Omit<ReturnType<typeof usePatchou>, "settings" | "setGraph"> & { settings: Settings };

export function TopBar({ settings, setEnabled, profile, undo, redo, savedAt }: Props) {
  const { enabled } = settings;
  return (
    <header data-tauri-drag-region className="flex h-10 shrink-0 items-center gap-3 border-b border-ink/5 bg-ground pl-3 pr-1.5">
      <Logo />
      <Profiles settings={settings} profile={profile} />
      <div data-tauri-drag-region className="ml-auto flex items-center gap-2">
        <Metrics enabled={enabled} />
        <button className="tool" title="Annuler (Ctrl+Z)" aria-label="Annuler" disabled={!undo} onClick={() => undo?.()}><Undo2 size={15} /></button>
        <button className="tool" title="Rétablir (Ctrl+Maj+Z)" aria-label="Rétablir" disabled={!redo} onClick={() => redo?.()}><Redo2 size={15} /></button>
        <Saved at={savedAt} />
        <button onClick={() => setEnabled(!enabled)} className={`button w-24 ${enabled ? "red" : "green"}`}>
          {enabled ? "Arrêter" : "Activer"}
        </button>
        <AppMenu version={settings.version} />
      </div>
      <WindowButtons />
    </header>
  );
}

export function Logo() {
  return (
    <h1 className="pointer-events-none flex items-center gap-2 text-sm font-semibold">
      <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden fill="none" strokeWidth="2.6" strokeLinecap="round">
        <path d="M4 8c8 0 8 8 16 8" stroke="var(--color-left-ch)" /><path d="M4 16c8 0 8-8 16-8" stroke="var(--color-right-ch)" />
      </svg>
      Patchou
    </h1>
  );
}

function Badge(p: { icon: LucideIcon; text: string; title: string; tone?: string }) {
  return (
    <span title={p.title} className="flex items-center gap-1.5 rounded-md border border-ink/10 px-2 py-0.5 font-mono text-xs tabular-nums text-soft">
      <p.icon size={13} className={p.tone ?? "text-dim"} aria-hidden />{p.text}
    </span>
  );
}

function Metrics({ enabled }: { enabled: boolean }) {
  const m = useLive((s) => ({ ...s.metrics, cpu: Math.round(s.metrics.cpu * 10) / 10 }));
  return (
    <>
      {enabled && <span className="font-mono text-xs tabular-nums text-soft" title="Temps depuis l'activation">{clock(m.uptime)}</span>}
      <Badge icon={Gauge} text={`${m.latency} ms`} title={m.latency
        ? "Retard ajouté aux sons que Patchou copie ou transforme. Une application reliée directement à une sortie n'a aucun retard."
        : "Aucun retard : Windows joue chaque application directement sur sa sortie."} />
      <Badge icon={TriangleAlert} text={`${m.lost} perte${m.lost > 1 ? "s" : ""}`} tone={m.lost ? "text-amber-400" : undefined}
        title="Petites coupures dans les sons que Patchou copie, depuis le lancement" />
      <Badge icon={Activity} text="48 kHz" title="Qualité de travail : 48 000 mesures du son par seconde" />
      <Badge icon={Cpu} text={`${m.cpu.toLocaleString("fr-FR")} %`} title="Part du processeur utilisée par Patchou, fenêtre comprise" />
    </>
  );
}

function Saved({ at }: { at: number }) {
  const [now, setNow] = useState(at);
  useEffect(() => {
    if (!at) return;
    const t = setInterval(() => setNow(Date.now()), 5000);
    return () => clearInterval(t);
  }, [at]);
  if (!at) return null;
  const s = Math.max(0, Math.round((now - at) / 1000));
  const ago = s < 5 ? "à l'instant" : s < 60 ? `il y a ${s} s` : `il y a ${Math.floor(s / 60)} min`;
  return <span className="flex items-center gap-1 text-[11px] text-soft max-[1240px]:hidden"><Check size={12} className="text-emerald-400" />Enregistré {ago}</span>;
}

const close = (id: string) => document.getElementById(id)?.hidePopover();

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
    close("profiles");
  };
  return (
    <div className="flex items-center gap-1">
      <input aria-label="Nom du schéma" title="Clique pour renommer ce schéma" maxLength={40} value={name ?? settings.profile}
        onChange={(e) => setName(e.target.value)} onBlur={rename}
        onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }}
        className="h-6.5 rounded-lg bg-n100 px-2.5 text-sm text-soft field-sizing-content min-w-16 max-w-52 hover:bg-n200 hover:text-ink focus:text-ink" />
      <button className="tool" popoverTarget="profiles" aria-label="Changer de schéma" title="Changer de schéma"><ChevronDown size={15} /></button>
      <div id="profiles" popover="auto" className="menu">
        <p className="px-3 py-1 text-[11px] text-soft">Tes schémas</p>
        <p className="flex items-center gap-2 px-3 py-1.5 text-sm"><Check size={14} className="text-emerald-400" />{settings.profile}</p>
        {settings.profiles.map((p) => (
          <div key={p} className="flex items-center pr-1.5 hover:bg-n300">
            <button className="flex-1 truncate py-1.5 pl-[34px] pr-3 text-left text-sm" onClick={() => { profile("open_profile", p); close("profiles"); }}>{p}</button>
            <Remove onConfirm={() => profile("delete_profile", p)} name={p} />
          </div>
        ))}
        <div className="my-1 border-t border-n400" />
        <button className="menu-item" onClick={create}>Nouveau schéma</button>
      </div>
    </div>
  );
}

/** Deleting asks for a second click, without a dialog. */
function Remove({ name, onConfirm }: { name: string; onConfirm: () => void }) {
  const [sure, setSure] = useState(false);
  return sure
    ? <button autoFocus className="rounded px-2 py-0.5 text-xs text-red-300 hover:bg-red-500/20" onClick={onConfirm} onBlur={() => setSure(false)}>Supprimer ?</button>
    : <button className="rounded p-1 text-soft hover:text-ink" aria-label={`Supprimer ${name}`} onClick={() => setSure(true)}><Trash2 size={13} /></button>;
}

function AppMenu({ version }: { version: string }) {
  const [auto, setAuto] = useState(false);
  useEffect(() => { void call<boolean>("get_autostart").then((v) => setAuto(!!v)); }, []);
  return (
    <>
      <button className="tool" popoverTarget="menu" aria-label="Menu" title="Menu"><Menu size={15} /></button>
      <div id="menu" popover="auto" className="menu right">
        <label className="menu-item flex cursor-pointer items-center gap-2">
          <input type="checkbox" checked={auto} className="accent-emerald-500"
            onChange={(e) => { const on = e.target.checked; call("set_autostart", { on }).then(() => setAuto(on), () => {}); }} />
          Lancer avec Windows
        </label>
        <button className="menu-item" onClick={() => { run("open_recordings"); close("menu"); }}>Ouvrir les enregistrements</button>
        <div className="my-1 border-t border-n400" />
        <p className="px-3 py-1 text-[11px] text-soft">Version {version}, mises à jour automatiques</p>
      </div>
    </>
  );
}

function WindowButtons() {
  const win = DEMO ? null : getCurrentWindow();
  return (
    <div className="flex items-center gap-0.5">
      <button className="tool" aria-label="Réduire" onClick={() => win?.minimize()}><Minus size={15} /></button>
      <button className="tool" aria-label="Agrandir" onClick={() => win?.toggleMaximize()}><Square size={12} /></button>
      <button className="tool hover:!bg-red-500 hover:!text-white" aria-label="Fermer" title="Fermer (Patchou reste près de l'horloge)"
        onClick={() => win?.close()}><X size={15} /></button>
    </div>
  );
}
