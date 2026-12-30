import type { GraphNode, Kind, Level, Settings, State } from "./types";

const both = (v: number): Level => [v, v * 0.8];
const out = (id: string, name: string, level: number, more = {}) =>
  ({ id, name, volume: 0.7, muted: false, level: both(level), default: false, stream: false, ...more });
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
  mics: [{ id: "mic", name: "Microphone (Logitech PRO X Wireless Gaming Headset)", level: both(0.1) }],
  levels: { "denoise:1": both(0.1), "compressor:1": both(0.25), "balance:1": [0.02, 0.3], "record:1": both(0.2) },
  recording: { "record:1": 83 },
  metrics: { uptime: 754, latency: 52, lost: 0, cpu: 0.6, mixers: 2 },
  error: null,
};

const node = (kind: Kind, id: string, name: string, x: number, y: number, params = {}): GraphNode =>
  ({ id: `${kind}:${id}`, kind, key: ["app", "mic", "output"].includes(kind) ? id : "", name, x, y, params, off: false });
const wire = (from: string, to: string) => [0, 1].map((c) => ({ from, to, out: c, into: c }));

export const demoSettings: Settings = {
  enabled: true, profile: "Stream", profiles: ["Principal", "Soirée"], version: "0.2.0",
  graph: {
    nodes: [
      node("app", "chrome.exe", "Google Chrome", 0, 0),
      node("app", "rocketleague.exe", "Rocket League", 0, 210),
      node("mic", "mic", "Microphone (Logitech PRO X Wireless Gaming Headset)", 0, 460),
      node("balance", "1", "Gauche / droite", 380, -40, { position: 60 }),
      node("denoise", "1", "Anti-bruit", 380, 300),
      node("compressor", "1", "Compresseur", 380, 450),
      node("output", "speaker", "Haut-parleurs (High Definition Audio Device)", 760, 0),
      node("output", "headset", "Haut-parleurs (Logitech PRO X Wireless Gaming Headset)", 760, 200),
      node("output", "stream", "CABLE Input (VB-Audio Virtual Cable)", 760, 400),
      node("record", "1", "Enregistrement", 760, 600),
    ],
    links: [
      ...wire("app:chrome.exe", "balance:1"), ...wire("balance:1", "output:speaker"),
      ...wire("app:rocketleague.exe", "output:headset"), ...wire("app:rocketleague.exe", "output:stream"),
      ...wire("mic:mic", "denoise:1"), ...wire("denoise:1", "compressor:1"),
      ...wire("compressor:1", "output:stream"), ...wire("compressor:1", "record:1"),
    ],
  },
};
