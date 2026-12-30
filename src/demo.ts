import type { Settings, State } from "./types";

const out = (id: string, name: string, peak: number, more = {}) =>
  ({ id, name, volume: 0.7, muted: false, peak, default: false, stream: false, ...more });
const app = (exe: string, name: string, volume: number, peak: number, outputs: string[]) =>
  ({ exe, name, volume, muted: false, peak, outputs, stuck: false });

export const demoState: State = {
  apps: [
    app("chrome.exe", "Google Chrome", 0.8, 0.5, ["speaker"]),
    app("rocketleague.exe", "Rocket League", 1, 0.7, ["headset"]),
    { ...app("discord.exe", "Discord", 0.6, 0.2, ["headset"]), stuck: true },
    app("spotify.exe", "Spotify", 0.35, 0, []),
  ],
  outputs: [
    out("headset", "Haut-parleurs (Logitech PRO X Wireless Gaming Headset)", 0.7, { default: true }),
    out("speaker", "Haut-parleurs (High Definition Audio Device)", 0.4),
    out("stream", "CABLE Input (VB-Audio Virtual Cable)", 0.6, { stream: true }),
    out("screen", "HP 25mx (NVIDIA High Definition Audio)", 0),
  ],
  mics: [{ id: "mic", name: "Microphone (Logitech PRO X Wireless Gaming Headset)", peak: 0.3 }],
  error: null,
};

const node = (kind: "app" | "mic" | "output", key: string, name: string, x: number, y: number) =>
  ({ id: `${kind}:${key}`, kind, key, name, x, y, gain: 1 });

export const demoSettings: Settings = {
  enabled: true,
  graph: {
    nodes: [
      node("app", "chrome.exe", "Google Chrome", 40, 40),
      node("app", "rocketleague.exe", "Rocket League", 40, 170),
      node("app", "discord.exe", "Discord", 40, 300),
      node("mic", "mic", "Microphone (Logitech PRO X Wireless Gaming Headset)", 40, 450),
      node("output", "speaker", "Haut-parleurs (High Definition Audio Device)", 560, 40),
      node("output", "headset", "Haut-parleurs (Logitech PRO X Wireless Gaming Headset)", 560, 200),
      node("output", "stream", "CABLE Input (VB-Audio Virtual Cable)", 560, 380),
    ],
    links: [
      { from: "app:chrome.exe", to: "output:speaker" },
      { from: "app:rocketleague.exe", to: "output:headset" },
      { from: "app:rocketleague.exe", to: "output:stream" },
      { from: "app:discord.exe", to: "output:headset" },
      { from: "mic:mic", to: "output:stream" },
    ],
  },
};
