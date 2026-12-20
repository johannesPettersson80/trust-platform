import React, { memo, useState } from "react";
import { Handle, NodeToolbar, Position, type NodeProps } from "@xyflow/react";
import type { CanvasSummaryRow } from "../fleetModel";
import { BusNode } from "./BusNode";
import { useEditMode } from "./editMode";
import { protocolColor } from "./protocolMeta";
import { t, tint } from "./theme";
import {
  type ContainerNodeData,
  type EndpointNodeData,
  type ExternalNodeData,
  type HostNodeData,
  type RuntimeNodeData,
  type SlotNodeData,
} from "./types";

// Inline SVG icons (emojis render as tofu squares in the webview).
const svgProps = {
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.7,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
};
const ICONS = {
  host: (
    <svg width="17" height="17" viewBox="0 0 24 24" {...svgProps}>
      <rect x="3" y="4.5" width="18" height="6" rx="1.5" />
      <rect x="3" y="13.5" width="18" height="6" rx="1.5" />
      <circle cx="6.6" cy="7.5" r="1" fill="currentColor" stroke="none" />
      <circle cx="6.6" cy="16.5" r="1" fill="currentColor" stroke="none" />
    </svg>
  ),
  simulator: (
    <svg width="16" height="16" viewBox="0 0 24 24" {...svgProps}>
      <circle cx="12" cy="12" r="9" />
      <path d="M10 8l6 4-6 4z" />
    </svg>
  ),
  computer: (
    <svg width="16" height="16" viewBox="0 0 24 24" {...svgProps}>
      <rect x="3" y="4" width="18" height="13" rx="2" />
      <path d="M12 17v3M8 20h8" />
    </svg>
  ),
  chip: (
    <svg width="15" height="15" viewBox="0 0 24 24" {...svgProps}>
      <rect x="6.5" y="6.5" width="11" height="11" rx="1.5" />
      <path d="M9.5 3.5v3M14.5 3.5v3M9.5 17.5v3M14.5 17.5v3M3.5 9.5h3M3.5 14.5h3M17.5 9.5h3M17.5 14.5h3" />
    </svg>
  ),
  container: (
    <svg width="14" height="14" viewBox="0 0 24 24" {...svgProps}>
      <path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z" />
      <path d="M4 7.5L12 12l8-4.5M12 12v9" />
    </svg>
  ),
  external: (
    <svg width="14" height="14" viewBox="0 0 24 24" {...svgProps}>
      <circle cx="12" cy="12" r="9" />
      <path d="M3 12h18M12 3c2.6 2.4 4 5.6 4 9s-1.4 6.6-4 9c-2.6-2.4-4-5.6-4-9s1.4-6.6 4-9z" />
    </svg>
  ),
};

// Status → theme colour. Maps onto VS Code chart/status tokens (see theme.ts) so it tracks the
// user's theme; colour is always paired with a label (mode badge, hover card, inspector) for
// colour-blind safety.
export function healthColor(health: string): string {
  switch (health) {
    case "connected":
    case "simulate": // a runtime that answers while it simulates is live (it reports its mode apart)
      return t.ok;
    case "degraded":
      return t.warn;
    case "error":
    case "runtime_unreachable":
      return t.danger;
    default:
      return t.idle; // not_configured / configured_policy / pending / unknown
  }
}

// Ports are invisible plumbing: wires still anchor to their position, but the nub never shows — so a
// runtime's link ports don't read as dots that connect to nothing. Devices
// are added via the Edit-mode "+" slots, not by dragging from a handle, so nothing needs a visible port.
const PORT_STYLE: React.CSSProperties = {
  background: "transparent",
  width: 6,
  height: 6,
  border: "none",
  opacity: 0,
  minWidth: 0,
  minHeight: 0,
};

// §7 honesty: unproven/pending config renders ghost/dashed and never green.
const PENDING_STATES = new Set(["pending", "not_configured", "not_in_build", "configured_policy", "unknown", "disabled"]);
function isPending(health: string): boolean {
  return PENDING_STATES.has(health);
}



// A node card surface. Hairline border + soft role tint (theme-aware); dashed + dimmed when pending.
function cardStyle(
  pending: boolean,
  opts: { background?: string; border?: string; radius?: number } = {}
): React.CSSProperties {
  return {
    width: "100%",
    height: "100%",
    border: `1px ${pending ? "dashed" : "solid"} ${opts.border ?? t.border}`,
    borderRadius: opts.radius ?? t.radius,
    background: opts.background ?? t.surface,
    boxShadow: pending ? "none" : t.shadow,
    opacity: pending ? 0.9 : 1,
    transition: `box-shadow ${t.ease}, border-color ${t.ease}, opacity ${t.ease}`,
  };
}

// The theme colour of a tone the server gives: the server decides the tone, the canvas only draws it.
export function toneColor(tone: string | undefined): string | undefined {
  switch (tone) {
    case "ok":
      return t.ok;
    case "warning":
      return t.warn;
    case "error":
      return t.danger;
    case "neutral":
      return t.idle;
    case "muted":
      return t.protocolMuted;
    default:
      return undefined;
  }
}

// One status signal for a host/runtime: a quiet pill with a status-coloured dot + the state word.
// Replaces the old "mode badge that showed the state" + a separate dot (which said the same thing twice).
function StatusPill({
  health,
  label,
  tone,
  live: liveDot,
}: {
  health: string;
  label: string;
  tone?: string;
  live?: boolean;
}) {
  const c = tone ?? healthColor(health);
  const live = liveDot ?? (!tone && health === "connected");
  return (
    <span
      title={health}
      style={{
        flex: "none",
        display: "inline-flex",
        alignItems: "center",
        gap: 5,
        fontSize: 10,
        fontWeight: 600,
        color: t.textMuted,
        background: t.canvas,
        border: `1px solid ${t.border}`,
        borderRadius: t.pill,
        padding: "2px 8px 2px 6px",
        whiteSpace: "nowrap",
      }}
    >
      <span
        className={live ? "trust-dot trust-dot--live" : "trust-dot"}
        style={{ width: 7, height: 7, borderRadius: "50%", background: c, boxShadow: `0 0 0 3px ${tint(c, 0.16)}` }}
      />
      {label}
    </span>
  );
}

/** A hover card's rows as the server words them (specification 25 §5.15): label and value. */
function serverRows(rows: readonly CanvasSummaryRow[] | undefined): Array<[string, string]> {
  return (rows ?? []).map((row) => [row.label, row.value]);
}

// Hover-card: the "see more" details that don't belong on the minimal node body.
function HoverCard({ title, rows }: { title: string; rows: Array<[string, string]> }) {
  return (
    <div
      style={{
        minWidth: 180,
        maxWidth: 280,
        textAlign: "left",
        background: t.overlay,
        border: `1px solid ${t.border}`,
        borderRadius: t.radiusLg,
        boxShadow: t.shadowOverlay,
        padding: "9px 11px",
      }}
    >
      <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 6, color: t.text }}>{title}</div>
      {rows
        .filter(([, v]) => v)
        .map(([k, v]) => (
          <div key={k} style={{ display: "flex", gap: 10, fontSize: 11, lineHeight: 1.5 }}>
            <span style={{ color: t.textMuted, flex: "none", minWidth: 62 }}>{k}</span>
            <span style={{ color: t.text, overflowWrap: "anywhere" }}>{v}</span>
          </div>
        ))}
    </div>
  );
}

export const HostNode = memo(({ data }: NodeProps) => {
  const d = data as HostNodeData;
  const { computerAddress } = d;
  const [hover, setHover] = useState(false);
  return (
    <div
      role="group"
      aria-label={d.label}
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
      style={cardStyle(d.look !== undefined ? d.look === "pending" : isPending(d.health), {
        background: t.roleHostBg,
        border: t.roleHostBorder,
        radius: t.radiusLg,
      })}
    >
      <NodeToolbar isVisible={hover} position={Position.Top}>
        <HoverCard title={d.label} rows={serverRows(d.hover)} />
      </NodeToolbar>
      <div style={{ display: "flex", flexDirection: "column", gap: 5, padding: "8px 12px" }}>
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <span style={{ flex: "none", display: "flex", color: t.textMuted }}>{ICONS.host}</span>
          {/* Keep the name first at its natural width. The platform is on
              the same line only if it fits, and is always in the tooltip. */}
          <div
            title={d.platform ? `${d.label} · ${d.platform}` : d.label}
            style={{
              display: "flex", flex: 1, minWidth: 0, flexWrap: "wrap", alignContent: "flex-start",
              columnGap: 10, height: 18, lineHeight: "18px", whiteSpace: "nowrap", overflow: "hidden",
            }}
          >
            <strong style={{ flex: "1 1 auto", minWidth: 0, fontSize: 13.5, fontWeight: 600, color: t.text, overflow: "hidden", textOverflow: "ellipsis" }}>
              {d.label}
            </strong>
            {computerAddress && d.platform && d.platform !== d.label && (
              <span style={{ flex: "none", color: t.textMuted, fontSize: 11 }}>{d.platform}</span>
            )}
          </div>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          {(computerAddress || d.platform) && (
            <span
              title={computerAddress ?? d.platform}
              style={{ color: t.textMuted, fontSize: 12, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}
            >
              {computerAddress ?? d.platform}
            </span>
          )}
          {/* The word and its tone are the server's: an unreachable machine is a warning (amber). */}
          <StatusPill
            health={d.health}
            label={d.reachabilityWord ?? ""}
            tone={toneColor(d.reachabilityTone)}
            live={false}
          />
        </div>
      </div>
    </div>
  );
});
HostNode.displayName = "HostNode";

export const ContainerNode = memo(({ data }: NodeProps) => {
  const d = data as ContainerNodeData;
  const [hover, setHover] = useState(false);
  return (
    <div
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
      style={{ width: "100%", height: "100%", border: `1px dashed ${t.borderSubtle}`, borderRadius: t.radius, background: "transparent" }}
    >
      <NodeToolbar isVisible={hover} position={Position.Top}>
        <HoverCard title={d.label} rows={serverRows(d.hover)} />
      </NodeToolbar>
      <div style={{ display: "flex", alignItems: "center", gap: 8, padding: "8px 11px", color: t.text }}>
        <span style={{ display: "flex", color: t.textMuted }}>{ICONS.container}</span>
        <strong style={{ flex: 1, minWidth: 0, fontSize: 12, fontWeight: 600, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>{d.label}</strong>
        <span style={{ flex: "none", color: t.textMuted, fontSize: 10 }}>{d.status}</span>
      </div>
    </div>
  );
});
ContainerNode.displayName = "ContainerNode";

export const RuntimeNode = memo(({ data }: NodeProps) => {
  const d = data as RuntimeNodeData;
  const [hover, setHover] = useState(false);
  const { editMode } = useEditMode();
  // Only the server can say that the runtime is empty. A local draft or
  // project plant may already occupy its tile area.
  const showEmpty = d.emptyHint && !editMode && d.endpointCount === 0 && d.plantCount === 0;
  const dropTone =
    d.plantDropState === "current"
      ? t.accent
      : d.plantDropState === "eligible"
        ? t.accent
        : t.border;
  return (
    <div
      data-plant-drop-state={d.plantDropState}
      data-plant-drop-label={d.plantDropLabel}
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
      style={{
        ...cardStyle(d.look === "pending", {
          background: t.roleRuntimeBg,
          border: t.roleRuntimeBorder,
        }),
        display: "flex",
        flexDirection: "column",
        ...(d.plantDropState
          ? {
              outline: `${d.plantDropState === "current" ? 2 : 1}px ${d.plantDropState === "ineligible" ? "solid" : "dashed"} ${dropTone}`,
              outlineOffset: 2,
            }
          : {}),
      }}
    >
      <NodeToolbar isVisible={hover} position={Position.Top}>
        <HoverCard title={d.label} rows={serverRows(d.hover)} />
      </NodeToolbar>
      <Handle type="target" position={Position.Bottom} style={{ ...PORT_STYLE, left: "auto", right: d.portX }} />
      <Handle type="source" position={Position.Bottom} style={{ ...PORT_STYLE, left: d.portX }} />
      {/* Title over status: the name gets the full width (no truncation), status sits on its own row. */}
      <div style={{ display: "flex", flexDirection: "column", gap: 6, padding: "9px 12px" }}>
        <div style={{ display: "flex", alignItems: "flex-start", gap: 9 }}>
          <span title={d.icon} style={{ flex: "none", display: "flex", color: t.textMuted, marginTop: 1 }}>
            {ICONS[d.icon ?? "computer"]}
          </span>
          <strong
            title={d.label}
            style={{
              flex: 1,
              minWidth: 0,
              fontSize: 13,
              fontWeight: 600,
              color: t.text,
              lineHeight: 1.25,
              display: "-webkit-box",
              WebkitLineClamp: 2,
              WebkitBoxOrient: "vertical",
              overflow: "hidden",
              overflowWrap: "anywhere",
            }}
          >
            {d.label}
          </strong>
          {d.container && (
            <span title={`container: ${d.container}`} style={{ flex: "none", display: "inline-flex", alignItems: "center", color: t.textMuted, border: `1px solid ${t.border}`, borderRadius: t.radiusSm, padding: "2px 5px" }}>
              {ICONS.container}
            </span>
          )}
        </div>
        {(d.controlAddress || d.cycle) && (
          <div style={{ display: "flex", gap: 8, color: t.textMuted, fontSize: 12, lineHeight: "15px", whiteSpace: "nowrap" }}>
            {d.controlAddress && (
              <span title={d.controlAddress} style={{ overflow: "hidden", textOverflow: "ellipsis" }}>
                {d.controlAddress}
              </span>
            )}
            {d.cycle && <span title="Cycle time">{d.cycle}</span>}
          </div>
        )}
        <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
          {/* The state's word, tone and pulse are the server's: only a running runtime is green. */}
          <StatusPill
            health={d.health}
            label={d.stateWord ?? ""}
            tone={toneColor(d.statePill?.tone)}
            live={d.statePill?.live}
          />
          {d.runTarget === true && (
            <span
              title="Selected run target"
              style={{
                display: "inline-flex",
                alignItems: "center",
                border: `1px solid ${t.accent}`,
                borderRadius: t.pill,
                background: t.selectedBg,
                color: t.text,
                fontSize: 10.5,
                fontWeight: 650,
                lineHeight: 1,
                padding: "3px 7px",
              }}
            >
              Run target
            </span>
          )}
          {d.plantDropLabel && (
            <span
              data-plant-drop-cue
              aria-live="polite"
              title={d.plantDropLabel}
              style={{
                display: "inline-flex",
                minWidth: 0,
                maxWidth: "100%",
                border: `1px ${d.plantDropState === "ineligible" ? "solid" : "dashed"} ${dropTone}`,
                borderRadius: t.pill,
                padding: "3px 7px",
                color: d.plantDropState === "ineligible" ? t.textMuted : t.text,
                fontSize: 10.5,
                fontWeight: d.plantDropState === "current" ? 650 : 500,
                lineHeight: 1,
                whiteSpace: "nowrap",
                overflow: "hidden",
                textOverflow: "ellipsis",
              }}
            >
              {d.plantDropLabel}
            </span>
          )}
        </div>
      </div>
      {d.editUnavailable && (
        <div
          data-edit-unavailable
          style={{
            margin: "4px 12px", padding: "6px 9px", color: t.text,
            background: t.surface, borderRadius: t.radius, fontSize: 11.5,
            lineHeight: "15px", overflowWrap: "anywhere", whiteSpace: "normal",
          }}
        >
          {d.editUnavailable}
        </div>
      )}
      {showEmpty && (
        <div style={{ flex: 1, display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center", gap: 5, padding: "4px 16px 14px", textAlign: "center" }}>
          <div style={{ fontSize: 11.5, fontWeight: 600, color: t.textMuted }}>{d.emptyHint}</div>
          <div style={{ fontSize: 10.5, color: t.textSubtle, lineHeight: 1.5 }}>
            Use <span style={{ color: t.textMuted, fontWeight: 600 }}>Search for devices</span> to find equipment.
          </div>
        </div>
      )}
    </div>
  );
});
RuntimeNode.displayName = "RuntimeNode";

// Layout (app-icon style): protocol name on top, role in a coloured band below.
export const EndpointNode = memo(({ id, data }: NodeProps) => {
  const d = data as EndpointNodeData;
  // Whether it is a draft is the server's (specification 25 §5.3); drawing it muted and dashed is presentation.
  const draftLike = d.draft === true;
  const pc = draftLike ? t.protocolMuted : protocolColor(d.protocol);
  const statusTone = draftLike ? t.protocolMuted : healthColor(d.health);
  const [hover, setHover] = useState(false);
  // §10.2: EtherCAT segment slaves render as compact child rows inside the node (containment, no wires).
  const slaves = d.protocol === "ethercat" ? d.children ?? [] : [];
  const hasSlaves = slaves.length > 0;
  return (
    <div
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
      style={{
        width: "100%",
        height: "100%",
        display: "flex",
        flexDirection: "column",
        border: `1px ${draftLike || isPending(d.health) ? "dashed" : "solid"} ${tint(pc, draftLike ? 0.65 : 0.45)}`,
        borderRadius: t.radiusLg,
        background: draftLike || d.protocol === "simulated" || d.protocol === "loopback" || d.protocol === "gpio"
          ? t.roleEndpointBg
          : tint(pc, 0.08),
        boxShadow: d.dimmed || draftLike || isPending(d.health) ? "none" : t.shadow,
        overflow: "hidden",
        opacity: d.dimmed ? 0.32 : isPending(d.health) ? 0.9 : 1,
        transition: `box-shadow ${t.ease}, opacity ${t.ease}`,
      }}
    >
      <NodeToolbar isVisible={hover} position={Position.Top}>
        <HoverCard
          title={d.name}
          rows={[
            // A plant's exact persisted ID and state are hover details (specification 47 §5.1); a connection's
            // facts are the server's, as the panel's hover card words them (specification 25 §5.15).
            ...(d.kind === "plant"
              ? ([
                  ["plant id", String(d.plantId ?? "")],
                  ["state", String(d.state ?? "")],
                  ["detail", d.detail],
                ] as Array<[string, string]>)
              : serverRows(d.hover)),
          ]}
        />
      </NodeToolbar>
      <Handle type="source" position={Position.Bottom} style={PORT_STYLE} />
      <Handle type="target" position={Position.Bottom} style={PORT_STYLE} />
      <div style={{ position: "relative", flex: 1, display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center", gap: 3, padding: "3px 7px" }}>
        {/* Up to two lines, so a name such as "Simulated I/O" is not cut to "Simulated …"; the hover text keeps a longer one. */}
        <strong
          title={d.kind === "plant" ? d.name : d.protocolName}
          style={{
            boxSizing: "border-box",
            display: "-webkit-box",
            WebkitLineClamp: 2,
            WebkitBoxOrient: "vertical",
            width: "100%",
            minWidth: 0,
            padding: "0 8px",
            textAlign: "center",
            fontSize: 12,
            fontWeight: 700,
            lineHeight: 1.2,
            color: t.text,
            overflow: "hidden",
            overflowWrap: "anywhere",
          }}
        >
          {d.kind === "plant" ? d.name : d.protocolName}
        </strong>
        {d.kind !== "plant" && d.name && d.name !== d.protocolName && (
          <span
            data-connection-name
            title={d.name}
            style={{
              maxWidth: "100%",
              color: t.textMuted,
              fontSize: 11,
              lineHeight: 1.25,
              textAlign: "center",
              display: "-webkit-box",
              WebkitLineClamp: 2,
              WebkitBoxOrient: "vertical",
              overflowWrap: "anywhere",
              overflow: "hidden",
            }}
          >
            {d.name}
          </span>
        )}
        {(d.health === "disabled" || draftLike) && d.stateWord !== d.roleWord && (
          <StatusPill health={d.health} label={d.stateWord ?? ""} tone={draftLike ? t.protocolMuted : undefined} />
        )}
        <span
          className={!draftLike && d.health === "connected" ? "trust-dot trust-dot--live" : "trust-dot"}
          title={d.health}
          style={{
            position: "absolute",
            top: 5,
            right: 6,
            width: 7,
            height: 7,
            borderRadius: "50%",
            background: statusTone,
            boxShadow: `0 0 0 2.5px ${tint(statusTone, 0.16)}`,
          }}
        />
      </div>
      <div
        style={{
          background: tint(pc, 0.16),
          color: t.text,
          fontSize: 9.5,
          fontWeight: 600,
          letterSpacing: 0.4,
          textAlign: "center",
          padding: "2px 3px",
          borderTop: `2px solid ${pc}`,
          textTransform: "uppercase",
          whiteSpace: "nowrap",
          overflow: "hidden",
          textOverflow: "ellipsis",
        }}
      >
        {d.roleWord ?? ""}
      </div>
      {hasSlaves && (
        <div style={{ flex: "none", overflow: "hidden", background: t.canvas }}>
          {slaves.map((s) => (
            <div
              key={s.id}
              title={`${s.name}${s.channels ? ` · ${s.channels} ch` : ""}${s.detail ? ` · ${s.detail}` : ""}`}
              style={{ display: "flex", alignItems: "center", gap: 4, height: 17, padding: "0 5px", borderTop: `1px solid ${t.borderSubtle}` }}
            >
              <span style={{ flex: "none", width: 5, height: 5, borderRadius: "50%", background: healthColor(s.health ?? "") }} />
              <span style={{ flex: 1, minWidth: 0, fontSize: 10, color: t.text, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {s.model ?? s.name}
              </span>
              <span style={{ flex: "none", fontSize: 10, color: t.textMuted }}>·{s.slot}</span>
            </div>
          ))}
        </div>
      )}
      {d.addLabel && (
        <div style={{ flex: "none", height: 40, boxSizing: "border-box", padding: 4 }}>
          <AddCell
            label={d.addLabel}
            destination={d.name || d.protocolName || d.protocol}
            slot={{ add: "browse", targetId: id }}
          />
        </div>
      )}
    </div>
  );
});
EndpointNode.displayName = "EndpointNode";

export const ExternalNode = memo(({ data }: NodeProps) => {
  const d = data as ExternalNodeData;
  const [hover, setHover] = useState(false);
  return (
    <div
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
      style={{
        width: "100%",
        height: "100%",
        display: "flex",
        flexDirection: "column",
        justifyContent: "center",
        border: `1px dashed ${t.roleExternalBorder}`,
        borderRadius: t.radius,
        background: t.roleExternalBg,
        padding: "0 12px",
        opacity: d.dimmed ? 0.32 : 1,
        transition: `opacity ${t.ease}`,
      }}
    >
      <NodeToolbar isVisible={hover} position={Position.Top}>
        <HoverCard title={d.label} rows={serverRows(d.hover)} />
      </NodeToolbar>
      <Handle type="target" position={Position.Top} style={PORT_STYLE} />
      <Handle type="source" position={Position.Top} style={PORT_STYLE} />
      <div style={{ display: "flex", alignItems: "center", gap: 7 }}>
        <span style={{ flex: "none", display: "flex", color: t.textMuted }}>{ICONS.external}</span>
        <strong
          title={d.label}
          style={{
            flex: 1,
            minWidth: 0,
            fontSize: 12,
            fontWeight: 600,
            color: t.text,
            lineHeight: 1.25,
            display: "-webkit-box",
            WebkitLineClamp: 2,
            WebkitBoxOrient: "vertical",
            overflow: "hidden",
            overflowWrap: "anywhere",
          }}
        >
          {d.label}
        </strong>
      </div>
      {(d.sub || d.statePill) && (
        <div style={{ display: "flex", alignItems: "center", gap: 6, marginTop: 4 }}>
          {d.sub && <span title={d.sub} style={{ color: t.textMuted, fontSize: 11, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>{d.sub}</span>}
          {d.statePill && <StatusPill health={d.statePill.word} label={d.statePill.word} tone={toneColor(d.statePill.tone)} live={d.statePill.live} />}
        </div>
      )}
    </div>
  );
});
ExternalNode.displayName = "ExternalNode";

// §5.14 The cell itself is the action. Its name is available to a screen
// reader and on hover, leaving the body of the empty cell clear.
function AddCell({ label, destination, slot }: SlotNodeData) {
  const { onPickSlot } = useEditMode();
  const [pressed, setPressed] = useState(false);
  const title = `${label} · ${destination}`;
  return (
    <button
      type="button"
      className="trust-button nodrag nopan"
      data-runtime-slot={slot.add === "runtime" ? slot.targetId : undefined}
      data-canvas-add={slot.add === "device" ? slot.targetId : undefined}
      data-connection-add={slot.add === "browse" ? slot.targetId : undefined}
      data-workspace-add={slot.add === "setup" ? "" : undefined}
      title={title}
      aria-label={title}
      onPointerDown={() => setPressed(true)}
      onPointerUp={() => setPressed(false)}
      onPointerCancel={() => setPressed(false)}
      onPointerLeave={() => setPressed(false)}
      onKeyDown={(event) => {
        if (event.key === " " || event.key === "Enter") setPressed(true);
      }}
      onKeyUp={() => setPressed(false)}
      onBlur={() => setPressed(false)}
      onClick={(event) => {
        event.stopPropagation();
        onPickSlot(slot);
      }}
      style={{
        width: "100%", height: "100%", padding: 0, display: "flex",
        alignItems: "center", justifyContent: "center", boxSizing: "border-box",
        borderStyle: "dashed", borderWidth: 1.5, borderColor: t.textMuted,
        outlineOffset: -3, background: pressed ? t.selectedStrongBg : undefined,
      }}
    >
      <span aria-hidden="true" style={{ fontSize: slot.add === "browse" ? 22 : 34, fontWeight: 400, lineHeight: 1 }}>+</span>
    </button>
  );
}

export const SlotNode = memo(({ data }: NodeProps) => <AddCell {...(data as SlotNodeData)} />);
SlotNode.displayName = "SlotNode";

export const nodeTypes = {
  host: HostNode,
  container: ContainerNode,
  runtime: RuntimeNode,
  endpoint: EndpointNode,
  external: ExternalNode,
  bus: BusNode,
  slot: SlotNode,
};
