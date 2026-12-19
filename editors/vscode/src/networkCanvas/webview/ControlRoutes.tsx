import React from "react";
import { ViewportPortal, type Node, type NodeProps } from "@xyflow/react";
import type { CanvasControlRoute } from "../fleetModel";
import { toneColor } from "./nodes";
import { t } from "./theme";

interface ControlData extends Record<string, unknown> {
  route: CanvasControlRoute;
  to: string;
  port: number;
  pair: boolean;
}

function routeColor(route: CanvasControlRoute): string {
  return route.established ? t.accent : toneColor(route.tone) ?? t.textMuted;
}

/** Transport and availability are the server's words for this whole route. */
export function ControlBadge({ data }: NodeProps) {
  const { route, to } = data as ControlData;
  return (
    <div
      data-control-route={to}
      data-control-from={route.from}
      role="img"
      aria-label={`Control · ${route.label} · ${route.state}`}
      style={{
        display: "flex", alignItems: "center", justifyContent: "center",
        width: "100%", height: "100%", gap: 7, whiteSpace: "nowrap",
        background: t.surface, boxShadow: `0 0 0 2px ${t.canvas}`, borderRadius: t.pill,
        border: `1px ${route.established ? "solid" : "dashed"} ${routeColor(route)}`,
        color: t.text, fontSize: 11.5,
      }}
    >
      <span style={{ color: t.textMuted }}>Control</span>
      <strong>{route.label}</strong>
      <span style={{ width: 7, height: 7, borderRadius: "50%", background: toneColor(route.tone) }} />
      <span>{route.state}</span>
    </div>
  );
}

/** A separate layer in graph coordinates keeps editor control paths independent
 * of the program's mesh bus, cloud policies, and device connections. */
export function ControlRoutes({ nodes }: { nodes: Node[] }) {
  const captions = nodes.filter((node) => node.type === "control");
  if (!captions.length) return null;
  const frames = new Map(nodes.filter((node) => node.type === "host").map((node) => [node.id, node]));
  return (
    <ViewportPortal>
      <svg
        aria-hidden="true"
        width="1" height="1"
        style={{ position: "absolute", overflow: "visible", pointerEvents: "none", zIndex: 3 }}
      >
        {captions.map((node) => {
          const { route, to, port, pair } = node.data as ControlData;
          const local = frames.get(route.from);
          const remote = frames.get(to);
          if (!local || !remote) return null;
          const lane = node.position.y + Number(node.height) / 2;
          const x = local.position.x + Number(local.width) * (pair ? 1 : port);
          const y = pair ? lane : local.position.y;
          const endX = remote.position.x + (pair ? 0 : Number(remote.width) / 2);
          const above = remote.position.y < lane;
          const endY = pair ? lane : remote.position.y + (above ? Number(remote.height) : 0);
          const direction = above ? -1 : 1;
          const bend = Math.sign(endX - x) * Math.min(7, Math.abs(endX - x) / 2);
          const path = pair
            ? `M${x},${y} H${endX}`
            : `M${x},${y} V${lane + 7} Q${x},${lane} ${x + bend},${lane} H${endX - bend} Q${endX},${lane} ${endX},${lane + 7 * direction} V${endY}`;
          const color = routeColor(route);
          return (
            <g key={node.id} data-control-path={to}>
              <path d={path} fill="none" stroke={t.canvas} strokeWidth={5} />
              <path d={path} fill="none" stroke={color} strokeWidth={2} strokeDasharray={route.established ? undefined : "5 4"} />
              <circle cx={x} cy={y} r={3.5} stroke={color} strokeWidth={2} fill={t.surface} />
              <path
                d="M0,0 L-8,-4.5 V4.5 Z"
                transform={`translate(${endX},${endY}) rotate(${pair ? 0 : 90 * direction})`}
                fill={color}
              />
            </g>
          );
        })}
      </svg>
    </ViewportPortal>
  );
}
