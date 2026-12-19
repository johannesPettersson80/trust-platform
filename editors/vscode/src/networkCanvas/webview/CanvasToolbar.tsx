import React from "react";

import { t, tint } from "./theme";

interface CanvasToolbarProps {
  searchDraft: string;
  onSearch: (event: React.ChangeEvent<HTMLInputElement>) => void;
  onClearSearch: () => void;
  fieldIssueLabel?: string;
  fieldIssueTitle?: string;
  fault?: { label: string; targetNodeId: string };
  visibleFaultCount: number;
  onFocusFault: (nodeId: string) => void;
  filterOpen: boolean;
  onToggleFilter: () => void;
  searching: boolean;
  onSearchDevices: () => void;
  editMode: boolean;
  onToggleEdit: () => void;
}

// The toolbar owns presentation and keyboard controls only. Drawer selection and
// graph state remain in the canvas coordinator so this component cannot invent
// topology or persistence behavior.
export function CanvasToolbar({
  searchDraft,
  onSearch,
  onClearSearch,
  fieldIssueLabel,
  fieldIssueTitle,
  fault,
  visibleFaultCount,
  onFocusFault,
  filterOpen,
  onToggleFilter,
  searching,
  onSearchDevices,
  editMode,
  onToggleEdit,
}: CanvasToolbarProps) {
  return (
    <header
      style={{
        display: "flex",
        alignItems: "center",
        flexWrap: "wrap",
        gap: 8,
        padding: "10px 16px",
        borderBottom: `1px solid ${t.border}`,
        background: t.surface,
        zIndex: 5,
      }}
    >
      <button
        data-search-devices
        onClick={onSearchDevices}
        disabled={searching}
        style={toolbarButton(false, searching)}
        title="Find computers, USB devices and services on this network"
      >
        Search for devices
      </button>
      <input
        onChange={onSearch}
        value={searchDraft}
        aria-label="Find on canvas" placeholder="Find on canvas"
        style={{
          flex: "1 1 168px",
          minWidth: 0,
          background: t.inputBg,
          border: `1px solid ${t.inputBorder}`,
          borderRadius: t.radius,
          color: t.text,
          padding: "6px 10px",
          fontSize: 12,
        }}
      />
      {searchDraft.trim().length > 0 && (
        <button onClick={onClearSearch} title="Clear search" style={toolbarButton(false)}>
          Clear search
        </button>
      )}
      {fieldIssueLabel ? (
        <span style={ISSUE_PILL} title={fieldIssueTitle}>
          {fieldIssueLabel}
        </span>
      ) : fault ? (
        <button
          onClick={() => onFocusFault(fault.targetNodeId)}
          style={{ ...ISSUE_PILL, cursor: "pointer" }}
          title={fault.label}
        >
          {visibleFaultCount} issue{visibleFaultCount === 1 ? "" : "s"} · {fault.label}
        </button>
      ) : null}
      <button
        onClick={onToggleFilter}
        title="Filter connections by protocol"
        style={toolbarButton(filterOpen)}
      >
        Filter
      </button>
      <button
        onClick={onToggleEdit}
        data-canvas-edit
        aria-pressed={editMode}
        title="Show where you can add devices, runtimes and connections"
        style={toolbarButton(editMode)}
      >
        {editMode ? "Done" : "Edit"}
      </button>
    </header>
  );
}

function toolbarButton(
  active: boolean,
  disabled = false
): React.CSSProperties {
  return {
    border: `1px solid ${active ? t.accent : t.border}`,
    background: active ? tint(t.accent, 0.14) : "transparent",
    color: disabled ? t.textMuted : t.text,
    borderRadius: t.radius,
    padding: "6px 12px",
    fontSize: 12,
    fontWeight: 500,
    cursor: disabled ? "not-allowed" : "pointer",
    opacity: disabled ? 0.85 : 1,
    whiteSpace: "nowrap",
    transition: `background ${t.ease}, border-color ${t.ease}`,
  };
}

const ISSUE_PILL: React.CSSProperties = {
  border: `1px solid ${tint(t.danger, 0.5)}`,
  background: tint(t.danger, 0.12),
  color: t.danger,
  borderRadius: t.radius,
  padding: "6px 10px",
  fontSize: 11,
  fontWeight: 600,
  whiteSpace: "nowrap",
  maxWidth: 360,
  overflow: "hidden",
  textOverflow: "ellipsis",
};
