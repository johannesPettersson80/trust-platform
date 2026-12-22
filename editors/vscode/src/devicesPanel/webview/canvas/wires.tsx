// The lines of the canvas: how this computer reaches the others, the networks' lines, and the wires
// from every runtime to its devices (specification 25 §5.2 and §5.4). A solid line is proven, a
// dashed one is not; a pulse runs along a line that is in use; a wire with a fault is broken by a
// cross. A chip names what a line carries, and a click on it shows the connection or the computer.

import React from "react";
import { Lock } from "lucide-react";

import { protocolLook } from "../look";
import { RouteWords } from "./cards";
import type { FramePlace, Plan, Point, RouteChipPlace, RoutePlace, WirePlace } from "./plan";

const CORNER = 10;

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

/** The middle of the longest straight part of a line. */
function longestPart(points: Point[]): Point {
  let best = { length: -1, x: 0, y: 0 };
  points.slice(1).forEach((point, index) => {
    const before = points[index];
    const length = Math.hypot(point.x - before.x, point.y - before.y);
    if (length > best.length) {
      best = { length, x: (point.x + before.x) / 2, y: (point.y + before.y) / 2 };
    }
  });
  return { x: best.x, y: best.y };
}

/** The frame of a network with its line. */
function Frame({ frame }: { frame: FramePlace }) {
  return (
    <g className="frame">
      <rect
        x={frame.box.x}
        y={frame.box.y}
        width={frame.box.w}
        height={frame.box.h}
        rx={18}
      />
      <text x={frame.box.x + 20} y={frame.box.y + 27}>
        {frame.label}
      </text>
      <path className="bus" d={linePath(frame.bus)} />
      {frame.drops.map((drop) => (
        <path
          key={drop.id}
          className="bus"
          data-reachable={drop.reachable}
          d={linePath(drop.points)}
        />
      ))}
    </g>
  );
}

/** The line from this computer to another one, or to its network. */
function RouteLine({ route }: { route: RoutePlace }) {
  const path = linePath(route.points);
  return (
    <g className="route-line" data-tone={route.wire.tone}>
      <path className="route" data-proven={route.wire.proven} d={path} />
      {route.wire.live && <path className="pulse" data-arrow="none" d={path} pathLength={100} />}
    </g>
  );
}

/** How this computer reaches another one, on the way down to it. */
function RouteChip({
  place,
  selected,
  onSelect,
}: {
  place: RouteChipPlace;
  selected: boolean;
  onSelect: (id: string) => void;
}) {
  const { computer, route, at } = place;
  return (
    <button
      type="button"
      className="chip route-chip"
      style={{ left: at.x + 12, top: at.y }}
      data-dimmed={computer.dimmed === true}
      data-selected={selected}
      onClick={() => onSelect(computer.id)}
    >
      <RouteWords route={route} />
    </button>
  );
}

function Wire({
  wire,
  selected,
  onSelect,
}: {
  wire: WirePlace;
  selected: boolean;
  onSelect: (id: string) => void;
}) {
  const path = linePath(wire.points);
  const look = wire.wire;
  const { hue } = protocolLook(wire.protocol);
  if (look === undefined) {
    return <path className="wire invite-wire" d={path} />;
  }
  const broken = look.tone === "error";
  const cross = broken ? longestPart(wire.points) : undefined;
  return (
    <g
      className={`wire-group hue-${hue}`}
      data-dimmed={wire.dimmed}
      data-selected={selected}
      data-broken={broken}
    >
      <path className="wire" data-proven={look.proven} data-tone={look.tone} d={path} />
      {look.live && !broken && (
        <path className="pulse" data-arrow={look.arrow} d={path} pathLength={100} />
      )}
      {cross !== undefined && (
        <g className="cross" transform={`translate(${cross.x} ${cross.y})`}>
          <circle r={8} />
          <path d="M-3.2-3.2 3.2 3.2M3.2-3.2-3.2 3.2" />
        </g>
      )}
      {wire.item !== undefined && (
        <path
          className="wire-hit"
          d={path}
          onClick={() => wire.item !== undefined && onSelect(wire.item)}
        />
      )}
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
  return (
    <>
      <svg className="wires" width={plan.width} height={plan.height} aria-hidden="true">
        {plan.frames.map((frame) => (
          <Frame key={frame.id} frame={frame} />
        ))}
        {plan.routes.map((route) => (
          <RouteLine key={route.id} route={route} />
        ))}
        {plan.wires.map((wire) => (
          <Wire
            key={wire.id}
            wire={wire}
            selected={wire.item !== undefined && wire.item === selected}
            onSelect={onSelect}
          />
        ))}
      </svg>
      {plan.routeChips.map((place) => (
        <RouteChip
          key={`${place.computer.id}@${place.at.y}`}
          place={place}
          selected={place.computer.id === selected}
          onSelect={onSelect}
        />
      ))}
      {plan.wires.map((wire) =>
        wire.chip === undefined || wire.label === "" ? null : (
          <Chip
            key={wire.id}
            wire={wire}
            at={wire.chip}
            selected={wire.item !== undefined && wire.item === selected}
            onSelect={onSelect}
          />
        ),
      )}
    </>
  );
}

function Chip({
  wire,
  at,
  selected,
  onSelect,
}: {
  wire: WirePlace;
  at: Point;
  selected: boolean;
  onSelect: (id: string) => void;
}) {
  const className = `chip hue-${protocolLook(wire.protocol).hue}`;
  const style = { left: at.x + 12, top: at.y };
  const content = (
    <>
      {wire.wire?.secure === true && <Lock size={11} aria-label="Encrypted" />}
      {wire.label}
    </>
  );
  const { item } = wire;
  return item === undefined ? (
    <span className={className} style={style} data-dimmed={wire.dimmed}>
      {content}
    </span>
  ) : (
    <button
      type="button"
      className={className}
      style={style}
      data-dimmed={wire.dimmed}
      data-selected={selected}
      aria-label={`${wire.label} connection`}
      onClick={() => onSelect(item)}
    >
      {content}
    </button>
  );
}
