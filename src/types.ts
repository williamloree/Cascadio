export type Kind = "app" | "mic" | "output";
export type GraphNode = { id: string; kind: Kind; key: string; name: string; x: number; y: number; gain: number };
export type Link = { from: string; to: string };
export type Graph = { nodes: GraphNode[]; links: Link[] };
export type Settings = { graph: Graph; enabled: boolean };

export type AppState = {
  exe: string; name: string; volume: number; muted: boolean; peak: number; outputs: string[]; stuck: boolean;
};
export type OutputState = {
  id: string; name: string; volume: number; muted: boolean; peak: number; default: boolean; stream: boolean;
};
export type MicState = { id: string; name: string; peak: number };
export type State = { apps: AppState[]; outputs: OutputState[]; mics: MicState[]; error: string | null };
