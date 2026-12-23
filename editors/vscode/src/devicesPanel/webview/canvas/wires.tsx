// The lines of the canvas (specification 25 §5.7). Every line looks the same and says one thing: these two are
// connected. How the connection is stands on the device's card. Small words on the line itself name what it
// carries, and a click on them shows the connection. Only the way to the chosen device stands out.

import React from "react";
import { Lock } from "lucide-react";

import type { Plan, Point } from "./plan";
import { CORNER, type LinePlace } from "./wiring";

/** A line through `points` with rounded corners. */
export function linePath(points: Point[]): string {
  const [first, ...rest] = points;
  if (first === undefined) {
    return "";
  }
  let path = `M${first.x} ${first.y}`;
  rest.forEach((point, index) => {
    const before = points[index];
    const after = points[index + 2];
    if (after === undefined) {
      path += `L${point.x} ${point.y}`;
      return;
    }
    const cut = (to: Point) => {
      const length = Math.hypot(to.x - point.x, to.y - point.y);
      const part = length === 0 ? 0 : Math.min(CORNER, length / 2) / length;
      return { x: point.x + (to.x - point.x) * part, y: point.y + (to.y - point.y) * part };
    };
    const [enter, leave] = [cut(before), cut(after)];
    path += `L${enter.x} ${enter.y}Q${point.x} ${point.y} ${leave.x} ${leave.y}`;
  });
  return path;
}

function Wire({ line, onSelect }: { line: LinePlace; onSelect: (id: string) => void }) {
  const path = linePath(line.points);
  const { item } = line;
  return (
    <g className="wire-group" data-dimmed={line.dimmed}>
      <path className="wire" d={path} />
      {item !== undefined && <path className="wire-hit" d={path} onClick={() => onSelect(item)} />}
    </g>
  );
}

/** Everything of the canvas that lies under the cards. */
export function Wires({
  plan,
  selected,
  onSelect,
}: {
  plan: Plan;
  selected?: string;
  onSelect: (id: string) => void;
}) {
  const chosen = (items: string[]) => selected !== undefined && items.includes(selected);
  return (
    <>
      <svg className="wires" width={1} height={1} aria-hidden="true">
        {plan.frames.map(({ id, label, box }) => (
          <g key={id} className="frame">
            <rect x={box.x} y={box.y} width={box.w} height={box.h} rx={18} />
            <text x={box.x + 20} y={box.y + 27}>
              {label}
            </text>
          </g>
        ))}
        {plan.lines.map((line) => (
          <Wire key={line.id} line={line} onSelect={onSelect} />
        ))}
        {plan.lines
          .filter((line) => chosen(line.items))
          .map((line) => (
            <path key={line.id} className="wire-way" d={linePath(line.points)} />
          ))}
      </svg>
      {plan.labels.map((label) => {
        const look = {
          className: "line-label",
          style: { left: label.at.x, top: label.at.y, minWidth: label.width },
          "data-dimmed": label.dimmed,
        };
        const words = (
          <>
            {label.secure && <Lock size={11} aria-label="Encrypted" />}
            {label.words}
          </>
        );
        const { item } = label;
        return item === undefined ? (
          <span key={label.id} {...look} data-selected={chosen(label.items)}>
            {words}
          </span>
        ) : (
          <button
            key={label.id}
            type="button"
            {...look}
            data-selected={chosen(label.items)}
            aria-label={`${label.words} connection`}
            onClick={() => onSelect(item)}
          >
            {words}
          </button>
        );
      })}
    </>
  );
}
