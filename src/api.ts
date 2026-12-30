import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { demoSettings, demoState } from "./demo";
import type { Graph, Settings, State } from "./types";

/** Opened in a plain browser: sample data, nothing is written. */
export const DEMO = !("__TAURI_INTERNALS__" in window);

export const call = <T = void>(cmd: string, args?: Record<string, unknown>): Promise<T> =>
  DEMO ? Promise.resolve(undefined as T) : invoke<T>(cmd, args);

const EMPTY: State = { apps: [], outputs: [], mics: [], error: null };

export function useAiguillage() {
  const [state, setState] = useState<State>(DEMO ? demoState : EMPTY);
  const [settings, setSettings] = useState<Settings | null>(DEMO ? demoSettings : null);
  const [failure, setFailure] = useState<string | null>(null);

  useEffect(() => {
    if (DEMO) return;
    const stops = [
      listen<State>("state", (e) => setState(e.payload)),
      listen<Settings>("settings", (e) => setSettings(e.payload)),
    ];
    call<Settings>("get_settings").then(setSettings, (e) => setFailure(String(e)));
    call<State>("get_state").then(setState, (e) => setFailure(String(e)));
    return () => stops.forEach((s) => void s.then((stop) => stop()));
  }, []);

  const run = useCallback((cmd: string, args?: Record<string, unknown>) => {
    setFailure(null);
    call(cmd, args).catch((e) => setFailure(String(e)));
  }, []);

  const setGraph = useCallback((graph: Graph) => {
    setSettings((s) => s && { ...s, graph });
    run("save_graph", { graph });
  }, [run]);

  const setEnabled = useCallback((enabled: boolean) => {
    setSettings((s) => s && { ...s, enabled });
    run("set_enabled", { enabled });
  }, [run]);

  return { state, settings, setGraph, setEnabled, run, error: failure ?? state.error };
}

const icons = new Map<string, Promise<string | null>>();

export function useIcon(exe: string, running: boolean) {
  const [icon, setIcon] = useState<string | null>(null);
  useEffect(() => {
    if (!running) return;
    let live = true;
    if (!icons.has(exe)) icons.set(exe, call<string | null>("app_icon", { exe }).catch(() => null));
    void icons.get(exe)!.then((i) => live && setIcon(i ?? null));
    return () => { live = false; };
  }, [exe, running]);
  return icon;
}
