import React, { useState } from "react";
import type { CanvasAddGroup } from "../canvasCommands";
import { protocolColor } from "./protocolMeta";
import { encodePlantDragPayload, PLANT_DRAG_MIME } from "../plant/addFlow";
import {
  plantPickerPresentation,
  simulationGroup,
  SIMULATED_PLANT_ENTRY,
  type PlantPickerOption,
} from "./grouping";

// The add picker (specification 25 §5.9): the server groups the catalog and words each entry
// (`groups`); the pane draws them after the simulated plant's group and shows the advanced groups
// only on request.
export function AddPane({
  groups,
  target,
  plantOption,
  onChoose,
  onChoosePlant,
  onBeginPlantDrag,
  onEndPlantDrag,
  onDiscover,
  onClose,
}: {
  /** The catalog's groups as the server grouped them; undefined while the canvas holds no catalog. */
  groups?: readonly CanvasAddGroup[];
  target?: { id: string; name: string };
  plantOption?: PlantPickerOption;
  onChoose: (protocolId: string) => void;
  onChoosePlant?: () => void;
  onBeginPlantDrag?: () => string;
  onEndPlantDrag?: () => void;
  onDiscover: () => void;
  onClose: () => void;
}) {
  const [advancedOpen, setAdvancedOpen] = useState(false);
  // A plant is a product action, not a communication protocol. Its group shares the entries'
  // presentation only so all choices keep one visual taxonomy.
  const plantPresentation = plantOption
    ? plantPickerPresentation(plantOption)
    : undefined;
  const shown = [
    ...(plantPresentation ? [simulationGroup(plantPresentation.purpose)] : []),
    ...(groups ?? []),
  ];
  const visibleGroups = shown.filter((group) => !group.advanced || advancedOpen);
  const advancedCount = shown
    .filter((group) => group.advanced)
    .reduce((count, group) => count + group.entries.length, 0);

  const renderItem = (item: CanvasAddGroup["entries"][number]) => {
    const isPlant = item.protocol === SIMULATED_PLANT_ENTRY;
    const disabled = isPlant && plantPresentation?.disabled === true;
    return (
    <button
      key={item.protocol}
      onClick={() => isPlant ? onChoosePlant?.() : onChoose(item.protocol)}
      onKeyDown={(event) => {
        if (isPlant && (event.key === "Enter" || event.key === " ")) {
          event.preventDefault();
          onChoosePlant?.();
        }
      }}
      draggable={isPlant && !disabled}
      onDragStart={(event) => {
        if (!isPlant || disabled || !onBeginPlantDrag) return;
        const dragSessionId = onBeginPlantDrag();
        event.dataTransfer.effectAllowed = "copy";
        event.dataTransfer.setData(
          PLANT_DRAG_MIME,
          encodePlantDragPayload(dragSessionId)
        );
      }}
      onDragEnd={() => {
        if (isPlant) onEndPlantDrag?.();
      }}
      disabled={disabled}
      style={ITEM}
      title={item.purpose}
    >
      <span style={{ ...BADGE, background: isPlant ? "var(--trust-accent)" : protocolColor(item.protocol) }}>{item.badge}</span>
      <span style={{ display: "flex", flexDirection: "column", minWidth: 0 }}>
        <span style={ITEM_TITLE}>{item.title}</span>
        {item.purpose && (
          <span style={ITEM_PURPOSE}>
            {item.purpose}
          </span>
        )}
      </span>
    </button>
    );
  };

  return (
    <aside
      className="trust-inspector"
      style={PANEL}
      aria-label="Add device, connection, or simulated plant"
      data-target-runtime-id={target?.id}
    >
      <div className="trust-inspector__header">
        <div style={{ flex: 1, minWidth: 0 }}>
          <div className="trust-inspector__eyebrow" style={{ whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
            {target?.name ?? "runtime"}
          </div>
          <div className="trust-inspector__title">
            Add device, connection, or simulated plant
          </div>
        </div>
        <button onClick={onClose} aria-label="Close" style={iconBtn}>✕</button>
      </div>
      <div className="trust-section">
        <button className="trust-button trust-button--primary" onClick={onDiscover} style={{ width: "100%" }}>
          Discover devices and runtimes
        </button>
        <p className="trust-help" style={{ marginTop: 6, fontSize: 10.5, lineHeight: 1.3 }}>
          Scan first when hardware is already on the network.
        </p>
      </div>
      <div data-testid="add-picker-list" style={{ flex: 1, overflow: "auto", padding: "8px 10px" }}>
        {shown.length === 0 && groups === undefined ? (
          <p style={EMPTY}>Catalog unavailable (needs a runtime that serves the schema).</p>
        ) : shown.length === 0 ? (
          <p style={EMPTY}>No device or connection types are available.</p>
        ) : (
          <>
          {visibleGroups.map((g) => (
            <section key={g.label} role="group" aria-label={g.label} style={SECTION}>
              <div style={SECTION_HEADER}>
                <span className="trust-section__title" style={SECTION_LABEL}>
                  {g.label}
                </span>
                <span style={SECTION_RULE} aria-hidden="true" />
                <span style={SECTION_COUNT}>{g.entries.length}</span>
              </div>
              {g.entries.map(renderItem)}
            </section>
          ))}
          {advancedCount > 0 && (
            <section style={SECTION}>
              <button
                data-testid="add-picker-advanced-toggle"
                className="trust-button"
                onClick={() => setAdvancedOpen((open) => !open)}
                aria-expanded={advancedOpen}
                style={ADVANCED_TOGGLE}
              >
                <span>{advancedOpen ? "Hide" : "Show"} advanced integrations</span>
                <span style={SECTION_COUNT}>{advancedCount}</span>
              </button>
            </section>
          )}
          {groups === undefined && (
            <p style={EMPTY}>Device catalog unavailable. Project simulation remains configurable while the runtime is stopped.</p>
          )}
          </>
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
  borderRadius: "var(--trust-radius)",
  border: "1px solid var(--trust-border)",
  background: "var(--trust-surface)",
  color: "var(--trust-text)",
  cursor: "pointer",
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
const iconBtn: React.CSSProperties = {
  border: "none",
  background: "transparent",
  color: "var(--trust-text-muted)",
  fontSize: 14,
  cursor: "pointer",
  padding: 0,
};
const EMPTY: React.CSSProperties = { color: "var(--trust-text-muted)", fontSize: 11, padding: "6px 8px", lineHeight: 1.5 };
const SECTION: React.CSSProperties = { marginBottom: 2 };
const SECTION_HEADER: React.CSSProperties = { display: "flex", alignItems: "center", gap: 8, padding: "8px 6px 5px 6px" };
const SECTION_LABEL: React.CSSProperties = {
  flex: "none",
  margin: 0,
  whiteSpace: "nowrap",
  textTransform: "none",
  letterSpacing: 0,
};
const SECTION_RULE: React.CSSProperties = { flex: 1, height: 1, background: "var(--trust-border)" };
const SECTION_COUNT: React.CSSProperties = { flex: "none", fontSize: 9, fontWeight: 700, color: "var(--trust-text-subtle)", border: "1px solid var(--trust-border)", borderRadius: 999, padding: "0 6px", minWidth: 14, textAlign: "center", lineHeight: "15px" };
const ADVANCED_TOGGLE: React.CSSProperties = { width: "100%", justifyContent: "space-between", marginTop: 8 };
