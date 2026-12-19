import React, { useState } from "react";
import {
  BaseEdge,
  EdgeLabelRenderer,
  getSmoothStepPath,
  Position,
  type EdgeProps,
} from "@xyflow/react";
import { t } from "./theme";

// React Flow raises wires above their parent nodes and adds 1000 each
// for a selected node and edge. Keep their captions above both layers.
const CAPTION_Z = 3000;

// §8: edges are orthogonal with rounded corners + a casing in the canvas-bg colour
// so the wire reads clearly above nodes and the dotted background; protocol-coloured.
// Two ports in the same row both face down. Route their return leg through
// the assigned lane below the host frames (§5.13).
function sameRowPath(x: number, y: number, endX: number, endY: number, lane: number): string {
  const radius = Math.min(8, Math.abs(endX - x) / 2);
  const turn = Math.sign(endX - x) * radius;
  return `M${x},${y} V${lane - radius} Q${x},${lane} ${x + turn},${lane} H${endX - turn} Q${endX},${lane} ${endX},${lane - radius} V${endY}`;
}

export function CasedEdge({
  id,
  sourceX,
  sourceY,
  targetX,
  targetY,
  sourcePosition,
  targetPosition,
  data,
  markerStart,
  markerEnd,
}: EdgeProps) {
  // Each wire gets its own lane (centerY) so horizontal runs don't overlap.
  const centerY = typeof data?.centerY === "number" ? (data.centerY as number) : undefined;
  const [smoothPath, midpointX, midpointY] = getSmoothStepPath({
    sourceX,
    sourceY,
    targetX,
    targetY,
    sourcePosition,
    targetPosition,
    borderRadius: 8,
    ...(centerY !== undefined ? { centerY } : {}),
  });
  const path = centerY !== undefined && centerY > Math.max(sourceY, targetY) &&
      sourcePosition === Position.Bottom && targetPosition === Position.Bottom
    ? sameRowPath(sourceX, sourceY, targetX, targetY, centerY)
    : smoothPath;
  const labelX = centerY !== undefined ? (sourceX + targetX) / 2 : midpointX;
  const labelY = centerY ?? midpointY;
  const protocol = typeof data?.protocolName === "string" ? data.protocolName : "";
  const color = (data?.color as string) ?? t.accent;
  const dashed = data?.dashed ? "5 4" : undefined;
  const dimmed = Boolean(data?.dimmed);
  const [showHealthDetail, setShowHealthDetail] = useState(false);
  // The link's status and detail on hover, as the server words them (specification 25 §5.15).
  const healthDetail = typeof data?.hoverText === "string" ? data.hoverText.trim() : "";
  const hasHealthDetail = healthDetail.length > 0;

  return (
    <>
      <path
        d={path}
        fill="none"
        stroke={t.canvas}
        strokeWidth={5}
        strokeLinecap="round"
        opacity={dimmed ? 0.45 : 1}
      />
      <BaseEdge
        id={id}
        path={path}
        markerStart={markerStart}
        markerEnd={markerEnd}
        style={{ stroke: color, strokeWidth: 1.7, strokeDasharray: dashed, opacity: dimmed ? 0.32 : 1 }}
      />
      {protocol && (
        <EdgeLabelRenderer>
          <div
            data-link-protocol={id}
            style={{
              position: "absolute",
              transform: `translate(-50%, -50%) translate(${labelX}px, ${labelY}px)`,
              display: "inline-flex",
              alignItems: "center",
              gap: 4,
              pointerEvents: "none",
              whiteSpace: "nowrap",
              background: t.surface,
              boxShadow: `0 0 0 2px ${t.canvas}`,
              zIndex: CAPTION_Z,
              border: `1px solid ${color}`,
              borderRadius: t.radiusSm,
              color: t.text,
              padding: "2px 6px",
              fontSize: 10.5,
              fontWeight: 600,
              opacity: dimmed ? 0.32 : 1,
            }}
          >
            {data?.secure === true && (
              <svg role="img" aria-label="Secure link" width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
                <rect x="3" y="7" width="10" height="7" rx="1" />
                <path d="M5 7V5a3 3 0 0 1 6 0v2" />
              </svg>
            )}
            {protocol}
          </div>
        </EdgeLabelRenderer>
      )}
      {hasHealthDetail && (
        <path
          d={path}
          fill="none"
          stroke="transparent"
          strokeWidth={14}
          pointerEvents="stroke"
          tabIndex={0}
          role="img"
          aria-label={healthDetail}
          data-link-health=""
          onMouseEnter={() => setShowHealthDetail(true)}
          onMouseLeave={() => setShowHealthDetail(false)}
          onFocus={() => setShowHealthDetail(true)}
          onBlur={() => setShowHealthDetail(false)}
        >
          <title>{healthDetail}</title>
        </path>
      )}
      {hasHealthDetail && showHealthDetail && (
        <EdgeLabelRenderer>
          <div
            data-link-health-detail={id}
            role="status"
            style={{
              position: "absolute",
              transform: `translate(-50%, -50%) translate(${labelX}px, ${labelY}px)`,
              maxWidth: 280,
              padding: "5px 8px",
              border: `1px solid ${color}`,
              borderRadius: t.radius,
              background: t.overlay,
              color: t.text,
              boxShadow: t.shadow,
              fontSize: 11,
              lineHeight: 1.35,
              pointerEvents: "none",
              zIndex: CAPTION_Z + 1,
            }}
          >
            {healthDetail}
          </div>
        </EdgeLabelRenderer>
      )}
    </>
  );
}

export const edgeTypes = { cased: CasedEdge };
