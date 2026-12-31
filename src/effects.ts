import {
  AudioWaveform, ChartNoAxesColumn, ChevronsDownUp, CircleGauge, DoorOpen, Flame, MoveHorizontal,
  Repeat2, Split, Speech, Sparkles, Waves, type LucideIcon,
} from "lucide-react";
import type { EffectKind, Kind } from "./types";

export type Param = { key: string; label: string; min: number; max: number; def: number; unit: string; step: number };
type Effect = { kind: EffectKind; label: string; help: string; icon: LucideIcon; params: Param[] };

const p = (key: string, label: string, min: number, max: number, def: number, unit: string, step = 0.5): Param =>
  ({ key, label, min, max, def, unit, step });

/** Same limits as `Kind::params` in `src-tauri/src/model.rs` (checked by a test). */
export const EFFECTS: Effect[] = [
  { kind: "gain", label: "Volume", help: "Monte ou baisse le son à cet endroit.", icon: AudioWaveform,
    params: [p("level", "Niveau", -60, 24, 0, "dB")] },
  { kind: "balance", label: "Gauche / droite", help: "Place le son à gauche ou à droite.", icon: MoveHorizontal,
    params: [
      p("position", "Position", -100, 100, 0, "%", 1),
      p("left", "Gauche", -24, 24, 0, "dB"), p("right", "Droite", -24, 24, 0, "dB"),
    ] },
  { kind: "eq", label: "Égaliseur", help: "Règle les graves, les médiums et les aigus.", icon: ChartNoAxesColumn,
    params: ["32", "64", "125", "250", "500", "1000", "2000", "4000", "8000", "16000"]
      .map((f) => p(f, +f >= 1000 ? `${+f / 1000}k` : f, -12, 12, 0, "dB")) },
  { kind: "denoise", label: "Anti-bruit", help: "Garde la voix, enlève ventilateur et clavier.", icon: Sparkles, params: [] },
  { kind: "gate", label: "Porte de bruit", help: "Coupe le son quand tu ne parles pas.", icon: DoorOpen,
    params: [
      p("threshold", "Seuil", -80, 0, -50, "dB"), p("hold", "Maintien", 0, 500, 100, "ms", 5),
      p("release", "Fermeture", 10, 1000, 150, "ms", 10),
    ] },
  { kind: "compressor", label: "Compresseur", help: "Rapproche les sons forts et les sons faibles.", icon: ChevronsDownUp,
    params: [
      p("threshold", "Seuil", -60, 0, -18, "dB"), p("ratio", "Rapport", 1, 20, 4, ": 1"),
      p("attack", "Attaque", 0.1, 200, 10, "ms", 0.1), p("release", "Retour", 10, 1000, 100, "ms", 10),
      p("makeup", "Rattrapage", 0, 24, 0, "dB"),
    ] },
  { kind: "limiter", label: "Limiteur", help: "Aucun son ne dépasse le plafond.", icon: CircleGauge,
    params: [p("ceiling", "Plafond", -24, 0, -1, "dB"), p("release", "Retour", 10, 1000, 100, "ms", 10)] },
  { kind: "saturator", label: "Saturation", help: "Ajoute du grain, sans couper net.", icon: Flame,
    params: [p("drive", "Poussée", 0, 24, 6, "dB"), p("mix", "Dosage", 0, 100, 100, "%", 1)] },
  { kind: "delay", label: "Écho", help: "Répète le son un peu plus tard.", icon: Repeat2,
    params: [
      p("time", "Temps", 1, 1000, 250, "ms", 1), p("feedback", "Répétitions", 0, 90, 30, "%", 1),
      p("mix", "Dosage", 0, 100, 30, "%", 1),
    ] },
  { kind: "reverb", label: "Réverbération", help: "Donne l'impression d'une grande pièce.", icon: Waves,
    params: [
      p("size", "Taille", 0, 100, 50, "%", 1), p("damping", "Étouffement", 0, 100, 50, "%", 1),
      p("mix", "Dosage", 0, 100, 25, "%", 1),
    ] },
  { kind: "voice", label: "Modificateur de voix", help: "Change ta voix : à mettre entre ton micro et une sortie.", icon: Speech,
    params: [
      p("pitch", "Hauteur", -12, 12, 0, ""), p("robot", "Robot", 0, 100, 0, "%", 1),
      p("radio", "Radio", 0, 100, 0, "%", 1), p("echo", "Écho", 0, 100, 0, "%", 1),
    ] },
  { kind: "switch", label: "Sélecteur", help: "Branche deux micros dessus, et choisis lequel on entend.", icon: Split, params: [] },
];

export const effect = (kind: Kind) => EFFECTS.find((e) => e.kind === kind);
