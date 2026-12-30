import type { ReactNode } from "react";
import { at } from "../terminal";

type Props = { pz: string; title: string; active?: boolean; left: number; top: number; width: number; height: number; children: ReactNode };

export default function Box({ pz, title, active, left, top, width, height, children }: Props) {
  const line = active ? "pane fg-cyan bold" : "pane";
  return (
    <div data-pz={`Box.${pz}`} className={line} style={at(left, top, width, height)}>
      {`┌${"─".repeat(width - 2)}┐\n`}
      {`│${" ".repeat(width - 2)}│\n`.repeat(height - 2)}
      {`└${"─".repeat(width - 2)}┘`}
      {/* The pane cuts the line, so the title can have any width. */}
      <div className={line} style={at(1, 0, width - 2, 1)}>
        {`─ ${title} ${"─".repeat(width)}`}
      </div>
      <div className="pane" style={at(1, 1, width - 2, height - 2)}>
        {children}
      </div>
    </div>
  );
}
