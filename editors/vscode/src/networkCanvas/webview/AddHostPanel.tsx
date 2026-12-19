import React, { useState } from "react";

// §5.2 Connect existing runtime. On an added computer, keep the host identity
// even when its control address is reached through a local tunnel.
export function AddHostPanel({
  post,
  computerId,
  computerAddress,
  discovery,
  onClose,
  onSaved,
}: {
  post: (message: unknown) => void;
  computerId?: string;
  computerAddress?: string;
  discovery?: { endpoint: string; name: string };
  onClose: () => void;
  onSaved?: () => void;
}) {
  const [endpoint, setEndpoint] = useState(discovery?.endpoint ?? "");
  const [label, setLabel] = useState(discovery?.name ?? "");
  const [authToken, setAuthToken] = useState("");
  const addButton = React.useRef<HTMLButtonElement>(null);
  const onEnter = (event: React.KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") addButton.current?.click();
  };
  const [ports, setPorts] = useState<Array<{ label: string; description: string; endpoint: string }>>();
  const [waiting, setWaiting] = useState(false);
  const [retry, setRetry] = useState(false);
  React.useEffect(() => {
    const receive = (event: MessageEvent) => {
      if (event.data?.type === "serialPorts") setPorts(event.data.ports?.items ?? []);
      if (event.data?.type !== "existingRuntimeAdded" || !waiting) return;
      setWaiting(false);
      if (!event.data.ok) {
        setRetry(true);
        return;
      }
      onSaved?.();
      onClose();
    };
    window.addEventListener("message", receive);
    return () => window.removeEventListener("message", receive);
  }, [waiting, onSaved, onClose]);
  React.useEffect(() => {
    if (!computerId && !discovery) post({ type: "listSerialPorts" });
  }, [post, computerId, discovery]);
  const submit = () => {
    setWaiting(true);
    setRetry(false);
    post({ type: "addHost", endpoint, label, authToken, computerId });
  };

  return (
    <aside className="trust-inspector" style={PANEL} aria-label="Connect existing runtime">
      <div className="trust-inspector__header">
        <div style={{ flex: 1, minWidth: 0 }}>
          <div className="trust-inspector__eyebrow">Devices &amp; Connections / Runtime setup</div>
          <div className="trust-inspector__title">Connect existing runtime</div>
        </div>
        <button onClick={onClose} aria-label="Close" className="trust-button" style={CLOSE_BUTTON}>
          ✕
        </button>
      </div>
      <div className="trust-section trust-section--grow">
        <p className="trust-help" style={{ marginBottom: 12 }}>
          {computerAddress
            ? <>Connect a runtime on <strong>{computerAddress}</strong>. </>
            : "Add a truST runtime that is already running on another computer or controller. "}
          truST checks the address before it is shown as connected.
        </p>
        {!computerId && !discovery && (
          <div className="trust-field">
            <label htmlFor="runtime-port">USB serial port on this computer</label>
            <select className="trust-input" id="runtime-port" value={ports?.find((p) => p.endpoint === endpoint)?.endpoint ?? ""}
              onChange={(e) => setEndpoint(e.target.value)}>
              <option value="">{ports === undefined ? "Looking for ports…" : ports.length ? "Choose a port or type an address below" : "No USB ports listed"}</option>
              {ports?.map((port) => <option value={port.endpoint} key={port.endpoint}>{port.description} · {port.label}</option>)}
            </select>
            <div className="trust-field__message">
              Choose a board running truST. Listing ports does not contact any board.
            </div>
          </div>
        )}
        <div className="trust-field">
          <label htmlFor="runtime-endpoint">Runtime address</label>
          <input
            id="runtime-endpoint"
            value={endpoint}
            onChange={(e) => setEndpoint(e.target.value)}
            onKeyDown={onEnter}
            placeholder="10.0.0.5:5680"
            className="trust-input"
            autoFocus
          />
          <div className="trust-field__message">
            {computerAddress
              ? "Enter the host and port or a forwarded address. You can use tcp://host:port or tls://host:port."
              : "Host name or IP plus port. For USB use serial:///dev/ttyACM0 or serial://COM5. Also accepts tcp://host:port, tls://host:port and unix:///path/to/socket."}
          </div>
        </div>
        <div className="trust-field">
          <label htmlFor="runtime-name">Runtime name (optional)</label>
          <input
            id="runtime-name"
            className="trust-input"
            placeholder="Conveyor PLC"
            value={label}
            onChange={(e) => setLabel(e.target.value)}
            onKeyDown={onEnter}
          />
          <div className="trust-field__message">
            This name appears in the Target list for this workspace.
          </div>
        </div>
        <div className="trust-field">
          <label htmlFor="runtime-auth-token">Runtime auth token (optional)</label>
          <input
            id="runtime-auth-token"
            value={authToken}
            onChange={(e) => setAuthToken(e.target.value)}
            onKeyDown={onEnter}
            placeholder="Optional"
            className="trust-input"
            type="password"
          />
          <div className="trust-field__message">
            Paste the token configured for that runtime. Leave this empty when the runtime does not require one. VS Code stores it securely and never shows it on the canvas.
          </div>
        </div>
        {retry && <p role="alert" className="trust-help">Check the address and try again.</p>}
        <p className="trust-help" style={{ marginTop: 12 }}>
          Use Search for devices to find a runtime on USB or the network.
        </p>
      </div>
      <div className="trust-section" style={{ display: "flex", gap: 8 }}>
        <button
          ref={addButton}
          onClick={submit}
          disabled={waiting || !endpoint.trim()}
          className="trust-button trust-button--primary"
          style={{ flex: 1 }}
        >
          {waiting ? "Connecting…" : "Connect runtime"}
        </button>
      </div>
    </aside>
  );
}

const PANEL: React.CSSProperties = {
  position: "absolute",
  top: 0,
  right: 0,
  bottom: 0,
  width: 300,
  zIndex: 7,
};
const CLOSE_BUTTON: React.CSSProperties = {
  minHeight: 24,
  padding: 0,
  width: 26,
};
