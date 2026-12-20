import React, { useEffect, useState } from "react";
import type { DiscoverCandidate } from "../offlineComm";
import { t } from "./theme";

type Choice = { label: string } & (
  | { kind: "computer"; ssh: string }
  | { kind: "connect"; endpoint: string }
  | { kind: "service"; candidate: DiscoverCandidate; runtimeId: string }
);

interface Card {
  id: string;
  label: string;
  address: string;
  via: string;
  protocols: string[];
  actions: Choice[];
  note?: string;
  details?: string[];
  seenMs?: number;
}

interface Preview {
  running: boolean;
  error?: string;
  result?: { cards: Card[]; sources: Array<{ label: string; status: string }> };
}

export function useDeviceSearch(post: (message: unknown) => void) {
  const [preview, show] = useState<Preview>();
  useEffect(() => {
    const receive = (event: MessageEvent) => {
      if (event.data?.type === "deviceSearchResults") {
        show((current) => current && event.data);
      }
    };
    window.addEventListener("message", receive);
    return () => window.removeEventListener("message", receive);
  }, []);
  return {
    preview,
    start() {
      show({ running: true });
      post({ type: "searchDevices" });
    },
    dismiss() {
      if (preview) post({ type: "dismissSearch" });
      show(undefined);
    },
  };
}

interface Props {
  preview: Preview;
  onDismiss: () => void;
  onAdvanced: () => void;
  onChoose: (choice: Choice, name: string) => void;
}

// This region belongs to the canvas. Its cards are deliberately separate from
// the saved topology and never obscure its links or change its selection.
export function DevicePreview({ preview, onDismiss, onAdvanced, onChoose }: Props) {
  const { running, result, error } = preview;
  const cards = result?.cards ?? [];
  const sources = result?.sources ?? [];
  return (
    <section aria-label="Discovered devices" style={{
      flexShrink: 0, overflowY: "auto", maxHeight: "44%", background: t.surface,
      color: t.text, borderBottom: `1px solid ${t.border}`, padding: "8px 16px 12px",
    }}>
      <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
        <strong role="status">{running ? "Searching…" : "Found devices"} · {cards.length}</strong>
        <span style={{ flex: "1 1 200px", color: t.textMuted }}>Choose what to keep on the canvas.</span>
        <button className="trust-button" onClick={onAdvanced}>More search options</button>
        <button className="trust-button" onClick={onDismiss}>{running ? "Cancel search" : "Dismiss"}</button>
      </div>
      {error && <p role="alert">{error}</p>}
      {!running && !error && !cards.length && (
        <p>Check power, cables and network access. Use Edit to add a device by address.</p>
      )}
      {cards.length > 0 && <div style={{
        display: "grid", gap: 10, marginTop: 10,
        gridTemplateColumns: "repeat(auto-fit, minmax(min(224px, 100%), 1fr))",
      }}>
        {cards.map(card => (
          <article key={card.id} aria-label={card.label} data-discovery-card style={{
            display: "flex", flexDirection: "column", gap: 5, minWidth: 0, overflowWrap: "anywhere",
            border: `1px dashed ${t.roleHostBorder}`, borderRadius: t.radius, padding: "10px 12px",
            background: t.roleHostBg,
          }}>
            <div style={{ fontSize: 11, fontWeight: 600, color: t.textMuted }}>{card.via}</div>
            <strong style={{ fontSize: 14 }}>{card.label}</strong>
            <span>{card.address}</span>
            <div style={{ color: t.textMuted }}>{card.protocols.join(" · ")}</div>
            {card.note && <span>{card.note}</span>}
            {(card.details?.length || card.seenMs) ? <details style={{ color: t.textMuted }}>
              <summary style={{ cursor: "pointer" }}>Device details</summary>
              {card.details?.map((row, i) => <div key={i}>{row}</div>)}
              {card.seenMs && <div>Last seen {new Date(card.seenMs).toLocaleTimeString()}</div>}
            </details> : null}
            {card.actions.length > 0 && <div style={{ marginTop: "auto", display: "flex", gap: 6, flexWrap: "wrap", paddingTop: 4 }}>
              {card.actions.map((action, index) => (
                <button key={index} className="trust-button" onClick={() => onChoose(action, card.label)}>
                  {action.label}
                </button>
              ))}
            </div>}
          </article>
        ))}
      </div>}
      {sources.length > 0 && <details style={{ marginTop: 8 }}>
        <summary style={{ cursor: "pointer", color: t.textMuted }}>Search details · {sources.length} sources</summary>
        <dl style={{ display: "grid", gridTemplateColumns: "max-content 1fr", gap: "4px 12px" }}>
          {sources.map(source => <React.Fragment key={source.label}>
            <dt>{source.label}</dt><dd style={{ margin: 0 }}>{source.status}</dd>
          </React.Fragment>)}
        </dl>
      </details>}
    </section>
  );
}
