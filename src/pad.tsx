import type { ReactNode } from "react";
import { ink } from "./tablet";

type Place = { row: number; col: number };

/** The grid of buttons, drawn the same on the PC and on the tablet. */
export function Pad<B extends Place>({ rows, cols, buttons, cell }: {
  rows: number; cols: number; buttons: B[]; cell: (at: Place, button?: B) => ReactNode;
}) {
  const places = Array.from({ length: rows * cols }, (_, i) => ({ row: Math.floor(i / cols), col: i % cols }));
  return (
    <div className="grid size-full gap-2" style={{
      gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`, gridTemplateRows: `repeat(${rows}, minmax(0, 1fr))`,
    }}>
      {places.map((at) => (
        <div key={`${at.row}-${at.col}`} className="min-h-0 min-w-0">
          {cell(at, buttons.find((b) => b.row === at.row && b.col === at.col))}
        </div>
      ))}
    </div>
  );
}

/** What a button looks like; `className` holds what changes when it is chosen or pressed. */
export const face = (color: string, className = "") => ({
  style: { background: color, color: ink(color) },
  className: `relative grid size-full place-items-center overflow-hidden rounded-lg p-1.5 text-center leading-tight ${className}`,
});

export function Face({ src, label, icon }: { src?: string | null; label: string; icon?: ReactNode }) {
  if (!src) return <span className="grid max-w-full justify-items-center gap-1">{icon}<span className="line-clamp-3 max-w-full break-words">{label}</span></span>;
  return (
    <>
      <img src={src} alt="" draggable={false} className="absolute inset-0 size-full object-cover" />
      <span className="absolute inset-x-0 bottom-0 truncate bg-black/65 px-1.5 py-1 text-white">{label}</span>
    </>
  );
}
