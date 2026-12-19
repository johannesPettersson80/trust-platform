import React from "react";
import type { CanvasAddGroup } from "../canvasCommands";
import { protocolColor } from "./protocolMeta";
import { encodePlantDragPayload, PLANT_DRAG_MIME } from "../plant/addFlow";
import {
  plantPickerPresentation,
  simulationGroup,
  SIMULATED_PLANT_ENTRY,
  type PlantPickerOption,
} from "./grouping";

// Render the catalog for this destination (§5.9, §5.14). Every usable
// group is visible before a form opens, including advanced protocols.
export function AddPane({
  groups,
  target,
  plantOption,
  onChoose,
  onChoosePlant,
  onBeginPlantDrag,
  onEndPlantDrag,
  onClose,
}: {
  /** The catalog's groups as the server grouped them; undefined while the canvas holds no catalog. */
  groups?: readonly CanvasAddGroup[];
  target: { id: string; name: string };
  plantOption?: PlantPickerOption;
  onChoose: (protocolId: string) => void;
  onChoosePlant?: () => void;
  onBeginPlantDrag?: () => string;
  onEndPlantDrag?: () => void;
  onClose: () => void;
}) {
  const shown = [
    ...(plantOption?.eligible ? [simulationGroup(plantPickerPresentation(plantOption).purpose)] : []),
    ...(groups ?? []).filter((group) => group.entries.length > 0),
  ];
  const renderItem = (item: CanvasAddGroup["entries"][number]) => {
    const isPlant = item.protocol === SIMULATED_PLANT_ENTRY;
    return (
      <button
        key={item.protocol}
        className="trust-button"
        data-protocol={item.protocol}
        onClick={() => isPlant ? onChoosePlant?.() : onChoose(item.protocol)}
        draggable={isPlant}
        onDragStart={(event) => {
          if (!isPlant || !onBeginPlantDrag) return;
          const dragSessionId = onBeginPlantDrag();
          event.dataTransfer.effectAllowed = "copy";
          event.dataTransfer.setData(PLANT_DRAG_MIME, encodePlantDragPayload(dragSessionId));
        }}
        onDragEnd={() => {
          if (isPlant) onEndPlantDrag?.();
        }}
        style={ITEM}
        title={item.purpose}
      >
        <span style={{ ...BADGE, background: isPlant ? "var(--trust-accent)" : protocolColor(item.protocol) }}>{item.badge}</span>
        <span style={{ display: "flex", flexDirection: "column", minWidth: 0 }}>
          <span style={ITEM_TITLE}>{item.title}</span>
          {item.purpose && <span style={ITEM_PURPOSE}>{item.purpose}</span>}
        </span>
      </button>
    );
  };

  return (
    <aside className="trust-inspector" style={PANEL} aria-label="Add connection" data-target-runtime-id={target.id}>
      <div className="trust-inspector__header">
        <div style={{ flex: 1, minWidth: 0 }}>
          <div className="trust-inspector__eyebrow">Add connection</div>
          <div className="trust-inspector__title" style={{ overflowWrap: "anywhere", marginTop: 3 }}>{target.name}</div>
        </div>
        <button onClick={onClose} aria-label="Close" className="trust-button" style={{ minHeight: 24, padding: 0, width: 26 }}>✕</button>
      </div>
      <div className="trust-section" data-testid="add-picker-list" style={{ flex: 1, overflow: "auto", padding: "8px 10px" }}>
        {shown.map((g) => (
          <section key={g.label} role="group" aria-label={g.label} style={SECTION}>
            <div style={SECTION_HEADER}>
              <span className="trust-section__title" style={SECTION_LABEL}>{g.label}</span>
              <span style={SECTION_RULE} aria-hidden="true" />
              <span style={SECTION_COUNT}>{g.entries.length}</span>
            </div>
            {g.entries.map(renderItem)}
          </section>
        ))}
        {shown.length === 0 ? (
          <p style={EMPTY}>No device or connection types are available.</p>
        ) : groups === undefined && (
          <p style={EMPTY}>Device catalog unavailable. Project simulation remains configurable while the runtime is stopped.</p>
        )}
      </div>
    </aside>
  );
}

const PANEL: React.CSSProperties = {
  position: "absolute",
  top: 0,
  right: 0,
  bottom: 0,
  width: 360,
  zIndex: 7,
};
const ITEM: React.CSSProperties = {
  display: "grid",
  gridTemplateColumns: "54px 1fr",
  alignItems: "center",
  gap: 9,
  width: "100%",
  textAlign: "left",
  padding: "7px 10px",
  marginBottom: 5,
  whiteSpace: "normal",
  overflowWrap: "anywhere",
};
const BADGE: React.CSSProperties = {
  boxSizing: "border-box",
  fontSize: 9,
  fontWeight: 800,
  color: "var(--trust-canvas)",
  borderRadius: 4,
  padding: "2px 5px",
  textTransform: "uppercase",
  textAlign: "center",
};
const ITEM_TITLE: React.CSSProperties = { fontSize: 12, color: "var(--trust-text)", fontWeight: 650 };
const ITEM_PURPOSE: React.CSSProperties = { fontSize: 10.5, color: "var(--trust-text-muted)", lineHeight: 1.28, whiteSpace: "normal" };
const EMPTY: React.CSSProperties = { color: "var(--trust-text-muted)", fontSize: 11, padding: "6px 8px", lineHeight: 1.5 };
const SECTION: React.CSSProperties = { marginBottom: 2 };
const SECTION_HEADER: React.CSSProperties = { display: "flex", alignItems: "center", gap: 8, padding: "8px 6px 5px 6px" };
const SECTION_LABEL: React.CSSProperties = {
  minWidth: 0,
  margin: 0,
  whiteSpace: "normal",
  textTransform: "none",
  letterSpacing: 0,
};
const SECTION_RULE: React.CSSProperties = { flex: 1, height: 1, background: "var(--trust-border)" };
const SECTION_COUNT: React.CSSProperties = { flex: "none", fontSize: 9, fontWeight: 700, color: "var(--trust-text-subtle)", border: "1px solid var(--trust-border)", borderRadius: 999, padding: "0 6px", minWidth: 14, textAlign: "center", lineHeight: "15px" };
