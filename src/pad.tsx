import type { ReactNode } from "react";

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

export const FACE = "grid size-full place-items-center overflow-hidden rounded-lg p-1.5 text-center leading-tight text-white";
