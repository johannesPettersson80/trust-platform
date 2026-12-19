import React, { useState } from "react";

// The local host opens this form directly. The runtime command creates the
// project and registers it with the workspace, without starting the program.
export function AddRuntimePanel({
  post,
  onClose,
}: {
  post: (message: unknown) => void;
  onClose: () => void;
}) {
  const [name, setName] = useState("");
  const [template, setTemplate] = useState("simulate");
  const [waiting, setWaiting] = useState(false);
  React.useEffect(() => {
    const receive = (event: MessageEvent) => {
      if (event.data?.type !== "localRuntimeAdded" || !waiting) return;
      setWaiting(false);
      if (event.data.ok) onClose();
    };
    window.addEventListener("message", receive);
    return () => window.removeEventListener("message", receive);
  }, [waiting, onClose]);
  return (
    <aside className="trust-inspector" style={{ position: "absolute", right: 0, top: 0, bottom: 0, width: 300, zIndex: 7 }}
      aria-label="Add a runtime">
      <div className="trust-inspector__header">
        <div style={{ flex: 1 }}>
          <div className="trust-inspector__eyebrow">This computer</div>
          <div className="trust-inspector__title">Add runtime</div>
        </div>
        <button onClick={onClose} aria-label="Close" className="trust-button">✕</button>
      </div>
      <form style={{ display: "flex", flexDirection: "column", flex: 1, minHeight: 0 }}
        onSubmit={(event) => {
          event.preventDefault();
          if (waiting) return;
          setWaiting(true);
          post({ type: "addRuntime", name, template });
        }}>
        <div className="trust-section trust-section--grow">
          <div className="trust-field">
            <label htmlFor="local-runtime-name">Runtime name</label>
            <input id="local-runtime-name" className="trust-input" required autoFocus
              value={name} onChange={(e) => setName(e.target.value)} placeholder="Filling" />
          </div>
          <div className="trust-field">
            <label htmlFor="local-runtime-template">Starting project</label>
            <select id="local-runtime-template" className="trust-input"
              value={template} onChange={(e) => setTemplate(e.target.value)}>
              <option value="simulate">Simulated I/O</option>
              <option value="empty">Empty project with loopback I/O</option>
            </select>
          </div>
          <p className="trust-help">
            Creates a project in this workspace. The runtime starts out stopped.
            Select its card under <strong>This computer</strong> and choose <strong>Start</strong> when ready.
          </p>
        </div>
        <div className="trust-section">
          <button type="submit" className="trust-button trust-button--primary" style={{ width: "100%" }} disabled={waiting}>
            {waiting ? "Creating…" : "Add runtime"}
          </button>
        </div>
      </form>
    </aside>
  );
}
