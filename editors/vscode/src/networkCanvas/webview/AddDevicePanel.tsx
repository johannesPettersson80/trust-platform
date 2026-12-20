import React, { useEffect, useMemo, useRef, useState } from "react";
import type {
  CommApplyResponse,
  CommProtocolSchema,
  CommSchemaResponse,
} from "../../communication/schemaForm";
import { visibleSchemaFields } from "../../communication/schemaForm";
import { Field } from "./SchemaFields";
import { t } from "./theme";

interface Props {
  schema?: CommSchemaResponse;
  applyResult?: CommApplyResponse;
  reachable: boolean;
  canSave?: boolean;
  setupMessage?: string;
  target?: { id: string; name: string };
  preselectProtocol?: string;
  preselectParams?: Record<string, unknown>; // prefill from a discovered candidate (§0.5 Browse→Add)
  post: (message: unknown) => void;
  onValidationStale?: () => void;
  onClose: () => void;
  onSaved?: (nodeId?: string) => void;
  /** Whether a form's request waits for its answer: the form's actions are disabled meanwhile
   * (specification 25 §5.9). */
  busy?: boolean;
}

const PANEL_STYLE: React.CSSProperties = {
  position: "absolute",
  top: 0,
  right: 0,
  bottom: 0,
  width: 360,
  maxWidth: "92vw",
  zIndex: 8,
};

function defaultsFor(protocol: CommProtocolSchema): Record<string, string> {
  const values: Record<string, string> = {};
  for (const field of protocol.fields) {
    if (field.default === undefined || field.default === null) {
      values[field.id] = "";
    } else if (typeof field.default === "object") {
      values[field.id] = JSON.stringify(field.default, null, 0);
    } else {
      values[field.id] = String(field.default);
    }
  }
  return values;
}

// Overlay discovered/prefill params over the schema defaults (Browse → Add, §0.5).
function valuesWithPrefill(
  protocol: CommProtocolSchema,
  prefill?: Record<string, unknown>
): Record<string, string> {
  const values = defaultsFor(protocol);
  if (prefill) {
    for (const field of protocol.fields) {
      if (field.id in prefill) {
        const v = prefill[field.id];
        values[field.id] =
          v === null || v === undefined ? "" : typeof v === "object" ? JSON.stringify(v) : String(v);
      }
    }
  }
  return values;
}

export function AddDevicePanel({ schema, applyResult, reachable, canSave = true, setupMessage, target, preselectProtocol, preselectParams, post, onValidationStale, onClose, onSaved, busy = false }: Props) {
  const protocols = useMemo(() => schema?.protocols ?? [], [schema]);
  const [protocolId, setProtocolId] = useState<string>(preselectProtocol ?? "");
  const [values, setValues] = useState<Record<string, string>>({});
  const preselectParamsKey = useMemo(
    () => JSON.stringify(preselectParams ?? null),
    [preselectParams]
  );
  const lastInitializedKey = useRef<string>("");

  const [withdrawn, setWithdrawn] = useState(false);
  const protocol = withdrawn ? undefined : protocols.find((p) => p.id === protocolId);
  const applyResultSignature = useMemo(
    () =>
      applyResult
        ? JSON.stringify({
            applied: applyResult.applied,
            lifecycle_effect: applyResult.lifecycle_effect,
            message: applyResult.message,
            field_errors: applyResult.field_errors ?? [],
          })
        : "",
    [applyResult]
  );
  const [editedAfterApplyResult, setEditedAfterApplyResult] = useState(false);
  const [clearedFieldErrors, setClearedFieldErrors] = useState<Set<string>>(
    () => new Set()
  );

  // Reset field values only when the selected protocol or prefill changes. The schema/meta stream can
  // refresh while the drawer is open; that must not wipe fields the user is actively editing.
  useEffect(() => {
    if (!protocol) {
      // Once a loaded form loses its protocol, reopen it explicitly. A
      // subsequent refresh must not rebind the user's entries.
      if (lastInitializedKey.current) setWithdrawn(true);
      return;
    }
    const initKey = `${protocol.id}\n${preselectParamsKey}`;
    if (lastInitializedKey.current !== initKey) {
      lastInitializedKey.current = initKey;
      setValues(valuesWithPrefill(protocol, preselectParams));
    }
  }, [protocol, preselectParams, preselectParamsKey]);

  useEffect(() => {
    setEditedAfterApplyResult(false);
    setClearedFieldErrors(new Set());
  }, [applyResultSignature]);

  const rawFieldErrors = new Map(
    (applyResult?.field_errors ?? []).map((e) => [e.field, e.message])
  );
  const fieldErrors = new Map(
    [...rawFieldErrors].filter(([field]) => !clearedFieldErrors.has(field))
  );
  const visibleApplyResult = editedAfterApplyResult ? undefined : applyResult;
  const visibleFields = protocol ? visibleSchemaFields(protocol, values) : [];

  const updateField = (fieldId: string, value: string) => {
    setValues((prev) => ({ ...prev, [fieldId]: value }));
    if (applyResult) {
      setEditedAfterApplyResult(true);
      onValidationStale?.();
      setClearedFieldErrors((prev) => {
        if (prev.has(fieldId)) {
          return prev;
        }
        const next = new Set(prev);
        next.add(fieldId);
        return next;
      });
    }
  };

  // Track that THIS panel issued a Save or an Apply (not a Test), so the close-on-success effect only
  // fires for an add the user just triggered — not a stale applyResult left over from before the panel
  // opened.
  const addingRef = useRef(false);
  const submit = (type: string) => {
    if (!protocol || busy) {
      return;
    }
    setEditedAfterApplyResult(false);
    setClearedFieldErrors(new Set());
    if (type === "commSave" || type === "commApplyLive") {
      addingRef.current = true;
    }
    // The server converts the typed values by the schema and chooses the add action
    // (specification 25 §5.9).
    post({ type, protocol: protocol.id, values, runtimeId: target?.id, target: target?.id });
  };

  // On a successful Save or Apply, close the panel and select the added device, whose inspector form then
  // edits it, so that a second Save or Apply never adds it again (specification 25 §5.9). This also clears
  // the draft preview (no stale "DRAFT" lingering next to the saved device). Done synchronously so a
  // follow-up poll updating applyResult can't cancel it. (A Test keeps the panel open.)
  useEffect(() => {
    if (addingRef.current && applyResult?.applied) {
      addingRef.current = false;
      if (onSaved) {
        // The server answers the canvas node that draws the added connection (specification 25 §5.9).
        onSaved(applyResult.node_id);
      } else {
        onClose();
      }
    }
  }, [applyResult, onClose, onSaved]);

  const ok = visibleApplyResult && (visibleApplyResult.applied || visibleApplyResult.lifecycle_effect === "test_ok");
  const blocked = visibleApplyResult && visibleApplyResult.lifecycle_effect === "blocked";
  const lifecycleDetail =
    visibleApplyResult?.lifecycle_effect &&
    !["blocked", "test_ok"].includes(visibleApplyResult.lifecycle_effect)
      ? visibleApplyResult.lifecycle_effect
      : undefined;

  return (
    <aside className="trust-inspector" style={PANEL_STYLE} aria-label="Add device" data-form-runtime-id={target?.id}>
      <header className="trust-inspector__header">
        <div style={{ flex: 1, minWidth: 0 }}>
          <div className="trust-inspector__eyebrow">Devices & Connections / Add device or connection</div>
          <div className="trust-inspector__title">{protocol ? `Add ${protocol.title}` : "Add device"}</div>
          {target?.name && <div className="trust-inspector__eyebrow" style={{ marginTop: 2, overflowWrap: "anywhere" }}>on {target.name}</div>}
        </div>
        <button onClick={onClose} aria-label="Close" style={iconBtn}>✕</button>
      </header>

      <div className="trust-section trust-section--grow" style={{ paddingBottom: 18 }}>
        {(protocolId && !protocol) || protocols.length === 0 ? (
          <p className="trust-empty" role="status">
            {setupMessage ?? "This connection is no longer available on this runtime."} Close the form and reopen the connection on the intended runtime.
          </p>
        ) : (
          <>
            <div className="trust-field">
              <label>Protocol</label>
              <select
                className="trust-input"
                value={protocolId}
                onChange={(e) => setProtocolId(e.target.value)}
              >
                {!protocol && <option value={protocolId}>Choose a supported protocol</option>}
                {protocols.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.title}
                  </option>
                ))}
              </select>
            </div>
            {protocol?.purpose && (
              <p className="trust-help" style={{ marginBottom: 14 }}>{protocol.purpose}</p>
            )}

            {visibleFields.map((field) => (
              <Field
                key={field.id}
                field={field}
                value={values[field.id] ?? ""}
                error={fieldErrors.get(field.id)}
                onChange={(v) => updateField(field.id, v)}
              />
            ))}
          </>
        )}
      </div>

      {/* Pinned between the scroll body and the footer so the apply/validation result —
          especially its 2nd line — is never hidden behind the Save/Cancel footer. */}
      {visibleApplyResult && (
        <div
          className={`trust-message ${ok ? "trust-message--ok" : blocked ? "trust-message--error" : ""}`}
          style={{ margin: "0 14px 10px" }}
        >
          {visibleApplyResult.message || (ok ? "Applied." : "")}
          {lifecycleDetail && (
            <div className="trust-message__detail">{lifecycleDetail}</div>
          )}
        </div>
      )}

      {protocol && (
        <footer className="trust-section" style={{ display: "flex", flexWrap: "wrap", gap: 8, borderBottom: "none", borderTop: `1px solid ${t.border}`, background: t.surface }}>
          {canSave && <button disabled={busy} onClick={() => submit("commSave")} className="trust-button trust-button--primary" style={{ flex: 1 }}>Save</button>}
          <button onClick={onClose} className="trust-button">Cancel</button>
          {protocol?.supports_test && reachable && (
            <button disabled={busy} onClick={() => submit("commTest")} className="trust-button">Test</button>
          )}
          {reachable && (
            <button disabled={busy} onClick={() => submit("commApplyLive")} className="trust-button" style={{ flexBasis: "100%" }}>
              Apply to running runtime
            </button>
          )}
        </footer>
      )}
    </aside>
  );
}

const iconBtn: React.CSSProperties = {
  border: "none",
  background: "transparent",
  color: "var(--trust-text-muted)",
  fontSize: 14,
  cursor: "pointer",
  padding: 0,
};
