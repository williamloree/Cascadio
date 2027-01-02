import type { GraphNode, Kind, Level, Settings, State } from "./types";

const both = (v: number): Level => [v, v * 0.8];
const out = (id: string, name: string, level: number, more = {}) =>
  ({ id, name, volume: 0.7, muted: false, level: both(level), default: false, stream: false, hardware: false, ...more });
const app = (exe: string, name: string, volume: number, level: number, outputs: string[], copied = false) =>
  ({ exe, name, volume, muted: false, level: both(level), outputs, copied });

export const demoState: State = {
  apps: [
    app("chrome.exe", "Google Chrome", 0.8, 0.3, ["speaker"]),
    app("rocketleague.exe", "Rocket League", 1, 0.6, ["headset"]),
    app("discord.exe", "Discord", 0.6, 0.1, ["speaker"], true),
    app("spotify.exe", "Spotify", 0.35, 0, []),
  ],
  outputs: [
    out("headset", "Haut-parleurs (Logitech PRO X Wireless Gaming Headset)", 0.6, { default: true }),
    out("speaker", "Haut-parleurs (High Definition Audio Device)", 0.2),
    out("stream", "CABLE Input (VB-Audio Virtual Cable)", 0.4, { stream: true }),
    out("screen", "HP 25mx (NVIDIA High Definition Audio)", 0),
  ],
  mics: [{ id: "mic", name: "Microphone (Logitech PRO X Wireless Gaming Headset)", level: both(0.1), default: true, muted: false },
    { id: "mic2", name: "Réseau de microphones (PC-LM1E Audio)", level: both(0.2), default: false, muted: true }],
  tabs: ["radio.example"],
  levels: { "denoise:1": both(0.1), "compressor:1": both(0.25), "balance:1": [0.02, 0.3], "record:1": both(0.2) },
  recording: { "record:1": 83 },
  metrics: { uptime: 754, latency: 52, lost: 0, cpu: 0.6, mixers: 2 },
  error: null,
};

const node = (kind: Kind, id: string, name: string, x: number, y: number, params = {}): GraphNode =>
  ({ id: `${kind}:${id}`, kind, key: ["app", "mic", "output"].includes(kind) ? id : "", name, x, y, params, off: false });
const wire = (from: string, to: string) => [0, 1].map((c) => ({ from, to, out: c, into: c }));

export const demoSettings: Settings = {
  enabled: true, profile: "Stream", profiles: ["Principal", "Soirée"], version: "0.2.0", tabs: true,
  tablet: {
    on: true, rows: 3, cols: 4, buttons: [
      { row: 0, col: 0, color: "#2f6fd0", does: "sound", target: "Applaudissements" }, { row: 0, col: 1, color: "#b23b36", does: "sound", target: "Klaxon" },
      { row: 1, col: 0, color: "#7a4fc0", does: "voice", target: "Robot" }, { row: 2, col: 3, color: "#46586b", does: "stop", target: "" },
      { row: 1, col: 1, color: "#1f7a80", does: "block", target: "compressor:1" },
      { row: 2, col: 0, color: "#95600f", does: "volume", target: "headset" }, { row: 2, col: 1, color: "#b03f7c", does: "mute", target: "mic" },
    ],
  },
  voices: [
    { name: "Normale", own: false, pitch: 0, robot: 0, radio: 0, echo: 0 }, { name: "Grave", own: false, pitch: -4, robot: 0, radio: 0, echo: 0 },
    { name: "Démon", own: false, pitch: -10, robot: 30, radio: 0, echo: 35 }, { name: "Robot", own: false, pitch: 0, robot: 100, radio: 0, echo: 0 },
    { name: "Ma voix de boss", own: true, pitch: -7, robot: 10, radio: 0, echo: 20 },
  ],
  shortcuts: [{ keys: "Ctrl+Alt+KeyM", does: "mic", target: "" }, { keys: "F13", does: "sound", target: "Klaxon" }],
  sounds: ["Applaudissements", "Tambour", "Klaxon"].map((name) => ({ name, file: name })),
  graph: {
    nodes: [
      node("app", "chrome.exe", "Google Chrome", 0, 0),
      node("app", "rocketleague.exe", "Rocket League", 290, 0),
      node("mic", "mic", "Microphone (Logitech PRO X Wireless Gaming Headset)", 700, 0),
      node("mic", "mic2", "Réseau de microphones (PC-LM1E Audio)", 980, 0),
      node("switch", "1", "Sélecteur", 980, 330),
      node("balance", "1", "Gauche / droite", 0, 215, { position: 60 }),
      node("denoise", "1", "Anti-bruit", 700, 170),
      node("compressor", "1", "Compresseur", 700, 320),
      node("output", "speaker", "Haut-parleurs (High Definition Audio Device)", 0, 660),
      node("output", "headset", "Haut-parleurs (Logitech PRO X Wireless Gaming Headset)", 290, 660),
      node("output", "stream", "CABLE Input (VB-Audio Virtual Cable)", 580, 660),
      node("record", "1", "Enregistrement", 870, 660),
    ],
    links: [
      ...wire("app:chrome.exe", "balance:1"), ...wire("balance:1", "output:speaker"),
      ...wire("app:rocketleague.exe", "output:headset"), ...wire("app:rocketleague.exe", "output:stream"),
      ...wire("mic:mic", "denoise:1"), ...wire("denoise:1", "compressor:1"),
      ...wire("compressor:1", "output:stream"), ...wire("compressor:1", "switch:1"), ...wire("mic:mic2", "switch:1"), ...wire("switch:1", "record:1"),
    ],
  },
};
