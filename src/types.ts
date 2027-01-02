export type Kind = "app" | "mic" | "sounds" | "cast" | "tab" | "output" | "record" | EffectKind;
export type EffectKind =
  | "gain" | "balance" | "eq" | "compressor" | "limiter" | "gate" | "denoise" | "saturator" | "delay" | "reverb" | "voice" | "switch";
/** `key`: executable, device id, site of a tab, or the block a switch lets through. */
export type GraphNode = {
  id: string; kind: Kind; key: string; name: string; x: number; y: number;
  params: Record<string, number>; off: boolean;
};
/** One cable is one channel: 0 left, 1 right. */
export type Link = { from: string; to: string; out: number; into: number };
export type Graph = { nodes: GraphNode[]; links: Link[] };
export type Settings = { graph: Graph; enabled: boolean; profile: string; profiles: string[]; sounds: Sound[]; voices: Voice[]; shortcuts: Shortcut[]; tablet: Tablet; tabs: boolean; version: string };
/** A voice: its name, then the settings of the block. `own`: made by the user. */
export type Voice = { name: string; own: boolean; pitch: number; robot: number; radio: number; echo: number };
/** `target`: file of a sound, name of a voice, id of a block or of a device. */
export type PadButton = { row: number; col: number; color: string; does: "sound" | "voice" | "stop" | "block" | "volume" | "mute"; target: string; image?: string | null };
export type Tablet = { on: boolean; rows: number; cols: number; buttons: PadButton[] };
/** Same `target` as a button of the tablet. */
export type Shortcut = { keys: string; does: "sound" | "voice" | "stop" | "mic"; target: string };
export type Sound = { name: string; file: string };

export type Level = [number, number];
export type AppState = {
  exe: string; name: string; volume: number; muted: boolean; level: Level; outputs: string[]; copied: boolean;
};
export type OutputState = {
  id: string; name: string; volume: number; muted: boolean; level: Level; default: boolean; stream: boolean; hardware: boolean;
};
export type MicState = { id: string; name: string; level: Level; default: boolean; muted: boolean };
export type Metrics = { uptime: number; latency: number; lost: number; cpu: number; mixers: number };
export type State = {
  apps: AppState[]; outputs: OutputState[]; mics: MicState[]; tabs: string[]; levels: Record<string, Level>;
  recording: Record<string, number>; metrics: Metrics; error: string | null;
};
