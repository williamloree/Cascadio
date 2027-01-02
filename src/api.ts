import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { demoSettings, demoState } from "./demo";
import type { Graph, Settings, State } from "./types";

/** Opened in a plain browser: sample data, nothing is written. */
export const DEMO = !("__TAURI_INTERNALS__" in window);

export const call = <T = void>(cmd: string, args?: Record<string, unknown>): Promise<T> =>
  DEMO ? Promise.resolve(undefined as T) : invoke<T>(cmd, args);

/* What is playing, ten times a second. Kept out of React so that only what changed is drawn. */
let live: State = DEMO ? demoState : {
  apps: [], outputs: [], mics: [], tabs: [], levels: {}, recording: {}, error: null,
  metrics: { uptime: 0, latency: 0, lost: 0, cpu: 0, mixers: 0 },
};
const watchers = new Set<() => void>();
const setLive = (s: State) => { live = s; watchers.forEach((w) => w()); };
export const getLive = () => live;
export const watchLive = (w: () => void) => { watchers.add(w); return () => { watchers.delete(w); }; };

/** Draws again only when the selected value changes. */
export function useLive<T>(select: (s: State) => T): T {
  const last = useRef<{ text: string; value: T }>(null);
  return useSyncExternalStore(watchLive, () => {
    const value = select(live);
    const text = JSON.stringify(value) ?? "";
    if (last.current?.text !== text) last.current = { text, value };
    return last.current.value;
  });
}

let failure: string | null = null;
const failureWatchers = new Set<() => void>();
const setFailure = (f: string | null) => { failure = f; failureWatchers.forEach((w) => w()); };

export function run(cmd: string, args?: Record<string, unknown>) {
  setFailure(null);
  call(cmd, args).catch((e) => setFailure(String(e)));
}

export function useProblem() {
  const engine = useLive((s) => s.error);
  const own = useSyncExternalStore(
    (w) => { failureWatchers.add(w); return () => { failureWatchers.delete(w); }; }, () => failure);
  return own ?? engine;
}

const SAVE_EVERY = 60;

export function useCascadio() {
  const [settings, setSettings] = useState<Settings | null>(DEMO ? demoSettings : null);
  const [past, setPast] = useState<Graph[]>([]);
  const [future, setFuture] = useState<Graph[]>([]);
  const [savedAt, setSavedAt] = useState(0);
  const lastEdit = useRef({ tag: "", at: 0 });
  const pending = useRef<{ graph: Graph | null; timer: number }>({ graph: null, timer: 0 });

  useEffect(() => {
    if (DEMO) return;
    const target = getCurrentWindow().label;
    const stops = [
      listen<State>("state", (e) => setLive(e.payload), { target }),
      listen<Settings>("settings", (e) => setSettings(e.payload), { target }),
    ];
    // The state first: the blocks take their real size before the table is framed.
    call<State>("get_state").then(setLive)
      .then(() => call<Settings>("get_settings")).then(setSettings)
      .catch((e) => setFailure(String(e)));
    return () => stops.forEach((s) => void s.then((stop) => stop()));
  }, []);

  /** A slider sends dozens of changes a second: the last one always gets through. */
  const save = useCallback((graph: Graph) => {
    const p = pending.current;
    p.graph = graph;
    if (p.timer) return;
    const send = () => {
      if (!p.graph) { p.timer = 0; return; }
      run("save_graph", { graph: p.graph });
      setSavedAt(Date.now());
      p.graph = null;
      p.timer = window.setTimeout(send, SAVE_EVERY);
    };
    send();
  }, []);

  const show = useCallback((graph: Graph) => {
    setSettings((s) => s && { ...s, graph });
    save(graph);
  }, [save]);

  const graph = settings?.graph;
  /** Changes with the same `tag` in a row (one slider being moved) are undone together. */
  const setGraph = useCallback((next: Graph, tag = "") => {
    if (!graph || next === graph) return;
    const now = Date.now();
    const same = tag !== "" && lastEdit.current.tag === tag && now - lastEdit.current.at < 800;
    lastEdit.current = { tag, at: now };
    if (!same) setPast((p) => [...p.slice(-99), graph]);
    setFuture([]);
    show(next);
  }, [graph, show]);

  const undo = useCallback(() => {
    if (!graph || !past.length) return;
    setPast(past.slice(0, -1));
    setFuture([graph, ...future]);
    show(past[past.length - 1]);
  }, [graph, past, future, show]);

  const redo = useCallback(() => {
    if (!graph || !future.length) return;
    setFuture(future.slice(1));
    setPast([...past, graph]);
    show(future[0]);
  }, [graph, past, future, show]);

  const setEnabled = useCallback((enabled: boolean) => {
    setSettings((s) => s && { ...s, enabled });
    run("set_enabled", { enabled });
  }, []);

  /** Another setup: its history does not mix with this one. */
  const profile = useCallback((cmd: string, name: string) => {
    // A change still waiting belongs to the setup being left.
    const p = pending.current;
    if (p.graph) run("save_graph", { graph: p.graph });
    p.graph = null;
    if (cmd === "open_profile") { setPast([]); setFuture([]); }
    run(cmd, { name });
  }, []);

  return {
    settings, setGraph, setEnabled, profile, savedAt,
    undo: past.length ? undo : null, redo: future.length ? redo : null,
  };
}

const icons = new Map<string, Promise<string | null>>();

export function useIcon(exe: string, running: boolean) {
  const [icon, setIcon] = useState<string | null>(null);
  useEffect(() => {
    if (!running) return;
    let current = true;
    if (!icons.has(exe)) icons.set(exe, call<string | null>("app_icon", { exe }).catch(() => null));
    void icons.get(exe)!.then((i) => current && setIcon(i ?? null));
    return () => { current = false; };
  }, [exe, running]);
  return icon;
}
