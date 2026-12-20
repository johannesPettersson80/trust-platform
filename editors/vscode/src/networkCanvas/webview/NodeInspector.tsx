import React, { useEffect, useMemo, useState } from "react";
import { AdsClientSummary } from "./AdsClientSummary";
import type { AdsClientSummaryModel } from "./adsClientSummaryModel";
import { healthColor } from "./nodes";
import { protocolColor, protocolName } from "./protocolMeta";
import { t, tint } from "./theme";
import { Field, valuesFor } from "./SchemaFields";
import { browseAction } from "./browseActions";
import { runtimeNodeControlLayout, type RuntimeNodeControl } from "./runtimeNodeControls";
import { LOCAL_RUNTIME_NODE_ID } from "./types";
import type {
  CommApplyResponse,
  CommProtocolSchema,
  CommSchemaResponse,
} from "../../communication/schemaForm";
import type { CanvasSummaryRow } from "../fleetModel";
import { visibleSchemaFields } from "../../communication/schemaForm";
import { RemoveBrickActions } from "./RemoveBrickActions";
import { iconBtn, PANEL_STYLE } from "./inspectorChrome";
import { PlantInspector } from "./PlantInspector";

// §4 D + settings UX (2026-06-17/18): single-click a node → ONE side panel. It opens on a
// read-only SUMMARY (what it is + its current settings); an Edit button switches to the
// schema-driven form. Editing is file-based, so it works whether the device is stopped,
// offline, or running (Save writes config; "Apply live" pushes to a running runtime only when
// one is online). Non-configurable nodes (host/container/external) are summary-only.

export interface InspectorNode {
  owner?: string;
  id: string;
  type?: string;
  data: Record<string, unknown>;
}

interface Props {
  node: InspectorNode;
  inspectOwner?: () => void;
  schema?: CommSchemaResponse;
  params?: Record<string, unknown>; // the endpoint's current config values
  reachable: boolean; // a runtime is online → "Apply live" is possible
  canSave?: boolean;
  applyResult?: CommApplyResponse;
  onClose: () => void;
  onFocus: (nodeId: string) => void;
  onBrowse?: (node: InspectorNode) => void; // §0.5.2 browse what the endpoint exposes (tags/channels/globals)
  /** A socket block's `Traffic`: opens the block's traffic in the drawer (specification 25 §5.13). */
  onTraffic?: (node: InspectorNode) => void;
  /** A socket block's `Diagnose`: tests the block's link and shows the steps in the drawer (specification 25 §5.13). */
  onDiagnose?: (node: InspectorNode) => void;
  /** A saved plant's Configure plant: opens its setup editor (specification 47 §6.1). */
  onConfigurePlant?: () => void;
  /** A saved plant's Open in Control Studio (specification 47 §14.1). */
  onOpenControlStudio?: () => void;
  post: (message: unknown) => void;
  /** Whether a form's request waits for its answer: the form's actions are disabled meanwhile
   * (specification 25 §5.9). */
  busy?: boolean;
}

function str(value: unknown): string {
  return value === undefined || value === null ? "" : String(value);
}

/** The summary rows the server words for a connection or a runtime (`trust-lsp.devicesTopology`), as the
 * panel's inspector shows them (specification 25 §5.15): label, value and whether it is wide. */
function serverSummaryRows(d: Record<string, unknown>): Array<[string, string, boolean?]> {
  return ((d.summary as readonly CanvasSummaryRow[] | undefined) ?? []).map((row) => [
    row.label,
    row.value,
    row.wide,
  ]);
}


function editBreadcrumb(protocol: string): string {
  return `Edit ${protocolName(protocol)}`;
}


export function NodeInspector({ node, inspectOwner, schema, params, reachable, canSave = true, applyResult, onClose, onFocus, onBrowse, onTraffic, onDiagnose, onConfigurePlant, onOpenControlStudio, post, busy = false }: Props) {
  const protocol = str(node.data.protocol);
  const protoSchema = useMemo(
    () => (node.type === "endpoint" ? schema?.protocols.find((p) => p.id === protocol) : undefined),
    [schema, protocol, node.type]
  );
  // §0.5.2: the browse/expose button is now schema-driven — show it only when the backend advertises
  // the capability (comm.schema actions ∋ "browse_symbols") AND the UI has a presentation for it.
  const browse =
    node.type === "endpoint" && protoSchema?.actions.includes("browse_symbols")
      ? browseAction(protocol)
      : undefined;
  const [editing, setEditing] = useState(false);
  // Every node opens on its summary; reset when a different node is selected.
  useEffect(() => setEditing(false), [node.id, protoSchema?.id]);

  // A simulated plant opens in the shared inspector like every runtime child (specification 47 §5).
  if (node.data.kind === "plant") {
    return (
      <PlantInspector
        node={node}
        onConfigure={onConfigurePlant}
        onOpenControlStudio={onOpenControlStudio}
        onFocus={onFocus}
        onClose={onClose}
      />
    );
  }

  // A reported driver is a hardware fact. The server supplies its summary,
  // independently of any editable connection that uses the same protocol.
  if (node.data.kind === "driver") {
    return <SummaryView node={node} busy={busy} onFocus={onFocus} onClose={onClose} />;
  }

  // §8 P3b: a runtime node is where per-runtime lifecycle lives. Honest verbs — Start/Stop for the
  // local simulator we own, Connect/Disconnect for a remote we don't (never a fake remote "Stop").
  const isManaged = node.data.managed === true;
  const managedName = isManaged ? str(node.data.managedName) : "";
  // The language server decides the controls of a runtime node (specification 25 §5.5).
  const runtimeControls =
    node.type === "runtime"
      ? ((node.data.controls as RuntimeNodeControl[] | undefined) ?? [])
      : undefined;
  const onControl = (control: RuntimeNodeControl) => {
    if (control.kind === "controller") {
      post({
        type: "runtimeController",
        control: control.action,
        endpoint: str(node.data.controlEndpoint),
      });
      return;
    }
    switch (control.action) {
      case "runtimeConnect":
        post({
          type: "runtimeConnect",
          endpoint: str(node.data.controlEndpoint),
          label: str(node.data.label),
        });
        return;
      case "runtimeDisconnect":
        post({ type: "runtimeDisconnect", endpoint: str(node.data.controlEndpoint) });
        return;
      case "setAuthToken":
        post({ type: "setRuntimeAuthToken", endpoint: str(node.data.controlEndpoint) });
        return;
      case "managedStart":
        post({ type: "runtimeManagedStart", name: managedName });
        return;
      case "managedStop":
        post({ type: "runtimeManagedStop", name: managedName });
        return;
      case "setAsRunTarget":
        post({
          type: "setAsRunTarget",
          endpoint: str(node.data.controlEndpoint),
          isLocal: node.id === LOCAL_RUNTIME_NODE_ID,
          managedName,
        });
        return;
      case "openRuntimeLogs":
        // Managed runtimes have their own logs (fleet runtime logs); the sim uses the debug channel.
        if (managedName) {
          post({ type: "runtimeManagedLogs", name: managedName });
        } else {
          post({ type: "action", action: control.action });
        }
        return;
      case "none":
        return;
      default:
        // Local lifecycle + settings reuse the existing canvas action channel.
        post({ type: "action", action: control.action });
    }
  };

  if (editing && protoSchema && !inspectOwner) {
    return (
      <EditableEndpoint
        node={node}
        protoSchema={protoSchema}
        params={params}
        reachable={reachable}
        canSave={canSave}
        applyResult={applyResult}
        onBack={() => setEditing(false)}
        onClose={onClose}
        post={post}
        busy={busy}
      />
    );
  }

  return (
      <SummaryView
        node={node}
        protoSchema={protoSchema}
        applyResult={applyResult}
        inspectOwner={node.type === "endpoint" ? inspectOwner : undefined}
        onEdit={protoSchema && !inspectOwner ? () => setEditing(true) : undefined}
        onTest={
          node.type === "endpoint" && !inspectOwner && protoSchema?.supports_test && reachable
            ? () => post({ type: "commTest", protocol, params: params ?? {}, target: node.id })
            : undefined
        }
        busy={busy}
        onBrowse={onBrowse && browse ? () => onBrowse(node) : undefined}
        browseLabel={browse?.label}
        // The server gives a socket block's connection the traffic that `Traffic` opens.
        onTraffic={onTraffic && node.data.traffic ? () => onTraffic(node) : undefined}
        // `Diagnose` tests the same block, at the link and runtime that `Traffic` reads.
        onDiagnose={onDiagnose && node.data.traffic ? () => onDiagnose(node) : undefined}
        runtimeControls={runtimeControls}
      onControl={onControl}
      onIdentify={
        node.type === "runtime"
          ? () =>
              post({
                type: "identifyRuntime",
                name: str(node.data.label),
                endpoint: node.data.controlEndpoint ? str(node.data.controlEndpoint) : undefined,
              })
          : undefined
      }
      onClose={onClose}
      onFocus={onFocus}
    />
  );
}

// ---- read-only summary (default view for every node) ----
function SummaryView({
  node,
  protoSchema,
  applyResult,
  onEdit,
  inspectOwner,
  onTest,
  busy,
  onBrowse,
  browseLabel,
  onTraffic,
  onDiagnose,
  runtimeControls,
  onControl,
  onIdentify,
  onClose,
  onFocus,
}: {
  node: InspectorNode;
  protoSchema?: CommProtocolSchema;
  applyResult?: CommApplyResponse;
  onEdit?: () => void;
  inspectOwner?: () => void;
  onTest?: () => void;
  busy: boolean;
  onBrowse?: () => void;
  browseLabel?: string;
  onTraffic?: () => void;
  onDiagnose?: () => void;
  runtimeControls?: RuntimeNodeControl[];
  onControl?: (control: RuntimeNodeControl) => void;
  onIdentify?: () => void;
  onClose: () => void;
  onFocus: (id: string) => void;
}) {
  const d = node.data;
  const protocol = str(d.protocol);
  const resultApplies = applyResult?.protocol === protocol;
  const ok = resultApplies && (applyResult?.applied || applyResult?.lifecycle_effect === "test_ok");
  const blocked = resultApplies && applyResult?.lifecycle_effect === "blocked";
  // The ADS client's summary is the server's (`trust-lsp.devicesTopology`).
  const adsSummary =
    protocol === "ads" && protoSchema
      ? (d.adsSummary as AdsClientSummaryModel | undefined)
      : undefined;

  const [showAllActions, setShowAllActions] = useState(false);
  // S-14: a node inspector shows at most TWO visible secondary actions; any extras collapse behind an
  // overflow disclosure so a node never becomes a toolbar full of buttons.
  // `Identify` asks the runtime to blink its identify output; the server says when it can run.
  const identify = d.identify as { enabled?: boolean; reason?: string } | undefined;
  const runtimeControlLayout = runtimeNodeControlLayout(
    runtimeControls,
    onControl,
    [
      ...(identify && onIdentify
        ? [{ key: "identify", label: "Identify", enabled: identify.enabled === true, title: identify.reason, onClick: onIdentify }]
        : []),
      { key: "focus", label: "Focus", enabled: true, onClick: () => onFocus(node.id) },
    ],
    showAllActions
  );

  let title: string;
  let kindLabel: string;
  let accent: string | undefined;
  let health = "";
  // Each row's label, value and whether the value takes the whole width.
  const rows: Array<[string, string, boolean?]> = [];

  if (protoSchema) {
    // Endpoint with a known protocol: show its current settings (read-only).
    title = adsSummary ? "ADS device" : protocolName(protocol);
    kindLabel = adsSummary
      ? "ADS connection"
      : `${str(d.roleCaption)} · ${str(d.kind) === "field" ? "device" : "endpoint"}`;
    accent = protocolColor(protocol);
    health = str(d.health);
    if (!adsSummary) {
      rows.push(...serverSummaryRows(d));
    }
  } else {
    switch (node.type) {
      case "runtime":
        title = str(d.label);
        kindLabel = "Runtime";
        health = str(d.health);
        rows.push(...serverSummaryRows(d));
        break;
      case "host":
        // What the server calls it, as the panel does (`Computer` or `Chip`); a draft has no word yet.
        title = str(d.label);
        kindLabel = str(d.kindLabel) || "Computer";
        health = str(d.health);
        rows.push(...serverSummaryRows(d));
        break;
      case "container":
        title = str(d.label);
        kindLabel = str(d.kindLabel) || "Container";
        rows.push(...serverSummaryRows(d));
        break;
      case "external":
        // `Shared system` or `External system`, as the server calls it.
        title = str(d.label);
        kindLabel = str(d.kindLabel) || "External system";
        rows.push(...serverSummaryRows(d));
        break;
      case "endpoint":
        // Endpoint without a loaded schema: the server's rows, its protocol, role and state.
        title = str(d.name) || protocolName(protocol);
        kindLabel = d.kind === "driver" ? str(d.roleCaption) : `${str(d.roleCaption)} · endpoint`;
        health = str(d.health);
        rows.push(...serverSummaryRows(d));
        break;
      default:
        title = str(d.label) || str(d.name) || node.id;
        kindLabel = str(node.type) || "node";
    }
  }
  const shown = rows.filter(([, v]) => v);

  return (
    <aside className="trust-inspector" style={PANEL_STYLE} aria-label="Node summary">
      <header className="trust-inspector__header">
        {accent && <span style={{ flex: "none", width: 10, height: 10, borderRadius: 3, background: accent }} />}
        <div style={{ flex: 1, minWidth: 0 }}>
          <span className="trust-inspector__eyebrow" style={{ display: "block", marginBottom: 2 }}>Devices & Connections / {kindLabel}</span>
          <strong className="trust-inspector__title" style={{ display: "block", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>{title}</strong>
        </div>
        {health && (
          <span title={health} style={{ flex: "none", width: 10, height: 10, borderRadius: "50%", background: healthColor(health), boxShadow: `0 0 0 2px ${tint(healthColor(health), 0.18)}` }} />
        )}
        <button onClick={onClose} aria-label="Close" style={iconBtn}>✕</button>
      </header>
      <div className="trust-section trust-section--grow" style={{ paddingBottom: 18 }}>
        {node.owner && <div className="trust-help" style={{ marginBottom: 10, overflowWrap: "anywhere" }}>{node.owner}</div>}
        {adsSummary ? (
          <AdsClientSummary model={adsSummary} onEdit={onEdit} />
        ) : shown.length === 0 ? (
          <p className="trust-empty" style={{ padding: 0, textAlign: "left" }}>No further details.</p>
        ) : (
          shown.map(([k, v, wide]) => {
            // The server marks a value that takes the whole width, such as a list of connections.
            const longValue = wide === true;
            return (
            <div key={k} style={{ display: "grid", gridTemplateColumns: longValue ? "1fr" : "132px 1fr", gap: longValue ? 4 : 10, fontSize: 12, lineHeight: 1.55, marginBottom: longValue ? 12 : 7 }}>
              <span style={{ color: t.textMuted, overflowWrap: "anywhere" }}>{k}</span>
              <span style={{ color: t.text, overflowWrap: "anywhere", whiteSpace: longValue ? "pre-line" : undefined }}>{v}</span>
            </div>
            );
          })
        )}
      </div>
      {/* Pinned between the scroll body and the footer so the result message is never
          hidden behind the footer buttons. */}
      {resultApplies && applyResult && (applyResult.message || ok || blocked) && (
        <div
          className={`trust-message ${ok ? "trust-message--ok" : blocked ? "trust-message--error" : ""}`}
          style={{ margin: "0 14px 10px" }}
        >
          {applyResult.message || (ok ? "Test passed." : "")}
        </div>
      )}
      <footer className="trust-section" style={{ display: "flex", flexWrap: "wrap", gap: 8, borderBottom: "none", borderTop: `1px solid ${t.border}`, background: t.surface }}>
        {adsSummary && onBrowse ? (
          <button
            type="button"
            onClick={onBrowse}
            className="trust-button trust-button--primary"
            style={{ flex: 1 }}
          >
            Manage tags
          </button>
        ) : runtimeControls && onControl ? (
          <>
            {runtimeControlLayout.primary && (
              <button
                key={`${runtimeControlLayout.primary.action}:${runtimeControlLayout.primary.label}`}
                onClick={() => onControl(runtimeControlLayout.primary!)}
                disabled={!runtimeControlLayout.primary.enabled}
                className="trust-button trust-button--primary"
                style={{ flexBasis: "100%" }}
              >
                {runtimeControlLayout.primary.label}
              </button>
            )}
            {runtimeControlLayout.controller.length > 0 && (
              <div
                role="group"
                aria-label="Controller"
                style={{ display: "flex", flexWrap: "wrap", gap: 6, flexBasis: "100%", minWidth: 0 }}
              >
                {runtimeControlLayout.controller.map((item) => (
                  <button
                    key={item.key}
                    type="button"
                    onClick={item.onClick}
                    disabled={!item.enabled}
                    title={!item.enabled && item.reason ? `${item.label} — ${item.reason}` : item.label}
                    aria-description={!item.enabled && item.reason ? item.reason : undefined}
                    className="trust-button"
                    style={{ flex: "1 1 auto", minHeight: 26, padding: "3px 8px", fontSize: 11, minWidth: 0 }}
                  >
                    {item.label}
                  </button>
                ))}
              </div>
            )}
            {runtimeControlLayout.visibleSecondary.map((item) => (
              <button
                key={item.key}
                onClick={item.onClick}
                disabled={!item.enabled}
                title={item.title}
                className="trust-button"
                style={{ flex: 1 }}
              >
                {item.label}
              </button>
            ))}
            {runtimeControlLayout.hasOverflow && (
              <button
                onClick={() => setShowAllActions((value) => !value)}
                className="trust-button"
                style={{ flex: 1 }}
                aria-label={showAllActions ? "Show fewer actions" : "More actions"}
                title={showAllActions ? "Show fewer actions" : "More actions"}
              >
                {showAllActions ? "Less" : "⋯"}
              </button>
            )}
          </>
        ) : (
          <>
            {inspectOwner && (
              <button onClick={inspectOwner} className="trust-button">Show runtime</button>
            )}
            {onEdit && (
              <button onClick={onEdit} className="trust-button trust-button--primary" style={{ flex: 1 }}>Edit settings</button>
            )}
            {onTest && (
              <button disabled={busy} onClick={onTest} className="trust-button">Test</button>
            )}
            {onBrowse && (
              <button onClick={onBrowse} className="trust-button">{browseLabel ?? "Browse"}</button>
            )}
            {onTraffic && (
              <button onClick={onTraffic} className="trust-button" style={{ flex: 1 }}>Traffic</button>
            )}
            {onDiagnose && (
              <button onClick={onDiagnose} className="trust-button" style={{ flex: 1 }}>Diagnose</button>
            )}
            <button onClick={() => onFocus(node.id)} className="trust-button" style={onEdit || onTest || onBrowse || onTraffic || onDiagnose ? undefined : { flex: 1 }}>Focus</button>
          </>
        )}
      </footer>
    </aside>
  );
}

// ---- editable form (after pressing Edit) ----
function EditableEndpoint({
  node,
  protoSchema,
  params,
  reachable,
  canSave,
  applyResult,
  onBack,
  onClose,
  post,
  busy,
}: {
  node: InspectorNode;
  protoSchema: CommProtocolSchema;
  params?: Record<string, unknown>;
  reachable: boolean;
  canSave: boolean;
  applyResult?: CommApplyResponse;
  onBack: () => void;
  onClose: () => void;
  post: (message: unknown) => void;
  busy: boolean;
}) {
  const protocol = str(node.data.protocol);
  const health = str(node.data.health);
  // The form shows and edits the parameters that the server's view gave it, and its note, as Rust chose them: the
  // project's files' while they configure the connection (specification 25 §5.9).
  const formParams = node.data.formParams as Record<string, unknown> | undefined;
  const formNote = typeof node.data.formNote === "string" ? node.data.formNote : undefined;
  const [values, setValues] = useState<Record<string, string>>(() => valuesFor(protoSchema, formParams));
  const paramsKey = JSON.stringify(formParams ?? {});
  const schemaKey = `${protoSchema.id}:${protoSchema.fields.map((field) => field.id).join("|")}`;
  useEffect(() => {
    setValues(valuesFor(protoSchema, formParams));
  }, [node.id, schemaKey, paramsKey]);

  const fieldErrors = new Map((applyResult?.field_errors ?? []).map((e) => [e.field, e.message]));
  const visibleFields = visibleSchemaFields(protoSchema, values);
  const isDisabled = health === "disabled";
  const canDisable = protoSchema.actions.includes("disable") && !isDisabled;
  // The form names its connection by the node's identity, with the server's word on whether it is
  // the open project's and the parameters that the server's view gave the node, those that the
  // running runtime reported and those that the project's files hold; Rust resolves it and decides
  // what the form may change and which parameters each action names (specification 25 §5.9).
  const send = (type: string, extra?: Record<string, unknown>) => {
    post({
      type,
      protocol,
      values,
      connection: node.id,
      project: node.data.project,
      expectedParams: params,
      projectParams: node.data.projectParams,
      ...extra,
    });
  };

  const ok = applyResult && (applyResult.applied || applyResult.lifecycle_effect === "test_ok");
  const blocked = applyResult && applyResult.lifecycle_effect === "blocked";

  return (
    <aside className="trust-inspector" style={PANEL_STYLE} aria-label="Node settings">
      <header className="trust-inspector__header">
        <button onClick={onBack} aria-label="Back" title="Back to summary" style={iconBtn}>‹</button>
        <span style={{ flex: "none", width: 10, height: 10, borderRadius: 3, background: protocolColor(protocol) }} />
        <div style={{ flex: 1, minWidth: 0 }}>
          <div className="trust-inspector__eyebrow">Devices & Connections / {editBreadcrumb(protocol)}</div>
          <div className="trust-inspector__title">{protocolName(protocol)}</div>
          {node.owner && <div className="trust-inspector__eyebrow" style={{ overflowWrap: "anywhere" }}>{node.owner}</div>}
        </div>
        {health && (
          <span title={health} style={{ flex: "none", width: 10, height: 10, borderRadius: "50%", background: healthColor(health), boxShadow: `0 0 0 2px ${tint(healthColor(health), 0.18)}` }} />
        )}
        <button onClick={onClose} aria-label="Close" style={iconBtn}>✕</button>
      </header>

      <div className="trust-section trust-section--grow">
        {protoSchema.purpose && (
          <p className="trust-help" style={{ marginBottom: 14 }}>{protoSchema.purpose}</p>
        )}
        {formNote && (
          <div className="trust-message" style={{ marginBottom: 14 }}>{formNote}</div>
        )}
        {visibleFields.map((field) => (
          <Field
            key={field.id}
            field={field}
            value={values[field.id] ?? ""}
            error={fieldErrors.get(field.id)}
            onChange={(v) => setValues((prev) => ({ ...prev, [field.id]: v }))}
          />
        ))}
      </div>

      {/* Pinned between the scroll body and the footer so the save/validation result and
          the disabled note are never hidden behind the footer buttons. */}
      {applyResult && (applyResult.message || ok || blocked) && (
        <div
          className={`trust-message ${ok ? "trust-message--ok" : blocked ? "trust-message--error" : ""}`}
          style={{ margin: "0 14px 10px" }}
        >
          {applyResult.message || (ok ? "Saved." : "")}
        </div>
      )}
      {canSave && isDisabled && !applyResult && (
        <div className="trust-message" style={{ margin: "0 14px 10px" }}>
          This endpoint is disabled. Use Enable to turn it back on; restart the runtime to apply the change.
        </div>
      )}

      <footer className="trust-section" style={{ display: "flex", flexWrap: "wrap", gap: 8, borderBottom: "none" }}>
        <RemoveBrickActions
          identity={node.id}
          canRemove={canSave}
          description="Remove this endpoint from the project? This writes the config file and takes effect after restart."
          onRemove={() => send("commRemove")}
          busy={busy}
        >
          <>
            {canSave && <button disabled={busy} onClick={() => send("commSave", { action: "upsert" })} className="trust-button trust-button--primary" style={{ flex: 1 }}>{isDisabled ? "Enable" : "Save"}</button>}
            <button onClick={onClose} className="trust-button">Cancel</button>
            {protoSchema.supports_test && reachable && (
              <button disabled={busy} onClick={() => send("commTest")} className="trust-button">Test</button>
            )}
            {canSave && canDisable && (
              <button disabled={busy} onClick={() => send("commDisable", { action: "disable" })} className="trust-button">
                Disable
              </button>
            )}
            {reachable && (
              <button disabled={busy} onClick={() => send("commApplyLive", { action: "upsert" })} title="Push this config to the running runtime now" className="trust-button" style={{ flexBasis: "100%" }}>
                Apply to running runtime
              </button>
            )}
          </>
        </RemoveBrickActions>
      </footer>
    </aside>
  );
}
