import React from "react";
import { HOST_OPTIONS, WORKSPACE_OPTIONS } from "./setUpRuntime";

export function SetUpRuntimePanel({
  host,
  onConnect,
  onInstall,
  onChip,
  onClose,
}: {
  onConnect: () => void;
  onInstall: () => void;
  onClose: () => void;
} & ({ host: string; onChip?: never } | { host?: never; onChip: () => void })) {
  const title = host !== undefined ? "Add runtime" : "Add device";
  const choices = host !== undefined ? HOST_OPTIONS : WORKSPACE_OPTIONS;
  const actions = { connect: onConnect, install: onInstall, chip: onChip };
  return (
    <aside className="trust-inspector" style={PANEL} aria-label={title}>
      <div className="trust-inspector__header">
        <div style={{ flex: 1, minWidth: 0 }}>
          <div className="trust-inspector__eyebrow" style={{ overflowWrap: "anywhere" }}>{host ?? "Workspace"}</div>
          <div className="trust-inspector__title">{title}</div>
        </div>
        <button
          onClick={onClose}
          aria-label="Close"
          className="trust-button"
          style={{ minHeight: 24, padding: 0, width: 26 }}
        >
          ✕
        </button>
      </div>
      <div className="trust-section trust-section--grow">
        <div className="trust-button-grid trust-button-grid--single">
          {choices.map(({ id, label, detail }) => (
            <button
              key={id}
              data-workspace-action={host === undefined ? id : undefined}
              data-host-action={host !== undefined ? id : undefined}
              onClick={actions[id]}
              className="trust-button"
              style={OPTION_BUTTON}
            >
              <span style={{ fontSize: 12, fontWeight: 650 }}>{label}</span>
              <span className="trust-help" style={{ fontSize: 11, lineHeight: 1.4, margin: 0 }}>
                {detail}
              </span>
            </button>
          ))}
        </div>
      </div>
    </aside>
  );
}

const PANEL: React.CSSProperties = {
  position: "absolute",
  top: 0,
  right: 0,
  bottom: 0,
  width: 252,
  zIndex: 7,
};
const OPTION_BUTTON: React.CSSProperties = {
  alignItems: "stretch",
  flexDirection: "column",
  gap: 4,
  padding: "10px 12px",
  textAlign: "left",
  whiteSpace: "normal",
  width: "100%",
};
