// The controller bar as the sidebar draws it (specification 25 §6.1), in the layout the owner approved on 13 and 14
// December 2026: the Target drop-down with the square connection button at its right, the status line with the
// debugger's mark at its end, one toolbar drawn like VS Code's debug toolbar (Compile, the run place, Debug, and the
// labelled transfer place after its separator), the simulation speed row and the line that says why the target needs
// attention. The language server's answer says which
// control each place shows and what each control does; this module holds only the bar's styles, markup and the script
// that draws an answer, which the sidebar splices into its page.

/** The Codicon of each control: VS Code's own debug icons, so that the toolbar reads like its debug toolbar. */
const ICONS: Record<string, string> = {
  connect: "codicon-debug-disconnect",
  disconnect: "codicon-debug-connected",
  start: "codicon-debug-start",
  resume: "codicon-debug-continue",
  stop: "codicon-debug-stop",
  download: "codicon-cloud-download",
  onlineChange: "codicon-edit-code",
  debug: "codicon-debug-alt",
  endDebug: "codicon-bug",
};

export const CONTROLLER_BAR_STYLE = `
    .target-row {
      align-items: center;
      display: flex;
      gap: 4px;
    }
    .target-row .target-button {
      flex: 1 1 auto;
      min-width: 0;
    }
    .plug {
      align-items: center;
      background: transparent;
      border: 0;
      border-radius: 4px;
      color: var(--trust-debug-action);
      cursor: pointer;
      display: inline-flex;
      flex: 0 0 32px;
      height: 32px;
      justify-content: center;
      padding: 0;
      transition: background-color var(--trust-ease);
    }
    .plug[hidden] { display: none; }
    .plug[data-id="disconnect"] { color: var(--trust-ok); }
    .plug:disabled {
      color: var(--trust-text-muted);
      cursor: default;
    }
    .plug .codicon { font-size: 17px; }
    .status-line {
      align-items: center;
      display: grid;
      font-size: 12px;
      gap: 2px 6px;
      grid-template-columns: 7px minmax(0, 1fr) max-content;
      margin-top: 2px;
      min-height: 34px;
      overflow-wrap: anywhere;
    }
    .status-line .dot {
      background: var(--trust-text-muted);
      border-radius: 50%;
      height: 7px;
      width: 7px;
    }
    .status-line .dot[data-tone="running"] { background: var(--trust-ok); }
    .status-line .dot[data-tone="paused"] { background: var(--trust-warn); }
    .status-line .dot[data-tone="faulted"] { background: var(--trust-danger); }
    .status-line .state {
      color: var(--trust-text);
      min-width: 0;
    }
    .debugger-mark {
      align-items: center;
      color: var(--trust-debug-action);
      display: flex;
      gap: 4px;
    }
    .debugger-mark[hidden] { display: none; }
    .debugger-mark[data-kind="breakpoint"] { color: var(--trust-warn); }
    .debugger-mark .codicon { font-size: 14px; }
    .debugger-mark .codicon:not([class*="codicon-"]) { display: none; }
    .toolbar {
      align-items: center;
      border: 1px solid var(--trust-toolbar-border);
      border-radius: var(--trust-radius);
      display: grid;
      gap: 0;
      grid-template-columns: 40px 40px 40px minmax(32px, 1fr);
      padding: 2px 4px;
    }
    .tool {
      align-items: center;
      background: transparent;
      border: 0;
      border-radius: 4px;
      color: var(--trust-text);
      cursor: pointer;
      display: inline-flex;
      font-family: var(--vscode-font-family);
      font-size: 12px;
      gap: 7px;
      height: 32px;
      justify-content: center;
      min-width: 0;
      padding: 0;
      transition: background-color var(--trust-ease);
    }
    .tool .codicon { flex: none; font-size: 17px; }
    .tool:not(.labelled) .label { display: none; }
    .tool.labelled {
      padding-left: 6px;
      position: relative;
    }
    .tool.labelled::before {
      background: var(--trust-toolbar-border);
      content: "";
      height: 17px;
      left: 6px;
      position: absolute;
      width: 1px;
    }
    .tool.labelled .codicon { font-size: 16px; }
    .tool.labelled .label {
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .tool.labelled.label-clipped .label { display: none; }
    #ctl-debug { margin-inline: 3px; }
    .tool:disabled {
      color: color-mix(in srgb, var(--trust-text) 56%, var(--trust-panel));
      cursor: default;
      opacity: 1;
    }
    #ctl-run[data-id="start"]:enabled,
    #ctl-run[data-id="resume"]:enabled { color: var(--trust-debug-start); }
    #ctl-run[data-id="stop"]:enabled { color: var(--trust-debug-stop); }
    #ctl-debug:enabled { color: var(--trust-debug-action); }
    #ctl-debug[data-id="endDebug"] {
      background: var(--trust-selected-bg);
      box-shadow: inset 0 0 0 1px var(--trust-accent);
    }
    #compile[data-state="clean"] { color: var(--trust-ok); }
    #compile[data-tone="warning"] { color: var(--trust-warn); }
    #compile[data-tone="danger"] { color: var(--trust-danger); }
    .tool:enabled:hover,
    .plug:enabled:hover,
    .speed-change:enabled:hover {
      background: var(--trust-hover);
      border-color: transparent;
    }
    .tool:focus-visible,
    .plug:focus-visible,
    .speed-change:focus-visible {
      outline: 1px solid var(--trust-accent);
      outline-offset: 1px;
    }
    .speed-line {
      align-items: center;
      color: var(--trust-text-muted);
      display: flex;
      flex-wrap: wrap;
      font-size: 12px;
      gap: 0 6px;
      margin-top: 3px;
      min-height: 28px;
    }
    .speed-line[hidden] { display: none; }
    .speed-label {
      align-items: center;
      display: flex;
      gap: 6px;
      margin-right: auto;
      white-space: nowrap;
    }
    /* The speed and its reason stay together; where they do not fit beside the label, they go under it at the right. */
    .speed-value {
      align-items: center;
      display: inline-flex;
      gap: 4px;
      margin-left: auto;
      min-height: 28px;
      white-space: nowrap;
    }
    .speed-label .codicon { font-size: 14px; }
    .speed-change {
      align-items: center;
      background: transparent;
      border: 0;
      border-radius: 4px;
      color: var(--trust-debug-action);
      cursor: pointer;
      display: inline-flex;
      font: inherit;
      gap: 3px;
      justify-content: flex-end;
      min-height: 28px;
      min-width: 48px;
      padding: 0 4px;
    }
    .speed-change .codicon { font-size: 14px; }
    .speed-change:disabled {
      color: inherit;
      cursor: default;
      min-width: 0;
      opacity: 1;
      padding: 0;
    }
    .speed-change:disabled .codicon { display: none; }
    .speed-change:has(#speedValue:empty),
    #speedReason:empty { display: none; }
    .speed-change:has(#speedValue:not(:empty)) + #speedReason:not(:empty)::before { content: "· "; }
    .next-line,
    .control-message {
      font-size: 11.5px;
      line-height: 1.4;
      margin-top: 6px;
    }
    .next-line { color: var(--trust-text-muted); }
    .next-line[data-tone="faulted"] { color: var(--trust-danger); }
    .next-line:empty,
    .control-message:empty { display: none; }
    .control-message[data-kind="success"] { color: var(--trust-ok); }
    .control-message[data-kind="error"] { color: var(--trust-danger); }
    @media (max-width: 290px) {
      .status-line { grid-template-columns: 7px minmax(0, 1fr); }
      .debugger-mark { grid-column: 2; }
      .toolbar { grid-template-columns: 34px 34px 34px minmax(32px, 1fr); }
      #ctl-debug { margin-inline: 1px; }
    }
    @media (max-width: 245px) {
      .toolbar { grid-template-columns: repeat(4, minmax(32px, 1fr)); }
      #ctl-debug { margin: 0; }
      .tool.labelled::before { left: 0; }
    }
`;

/** A toolbar place: the Codicon and, for the labelled transfer place, the label; the script fills both in. */
function place(id: string, labelled = false): string {
  return (
    `<button id="ctl-${id}" class="tool${labelled ? " labelled" : ""}" type="button" data-control="${id}" disabled>` +
    `<span class="codicon" aria-hidden="true"></span><span class="label"></span>` +
    `</button>`
  );
}

export const CONTROLLER_BAR_MARKUP = `
        <div class="target-label">Target</div>
        <div class="target-row">
          <button id="targetButton" class="target-button" type="button">
            <span class="value" id="targetValue">Simulator</span>
            <span class="codicon codicon-chevron-down" aria-hidden="true"></span>
          </button>
          <button id="ctl-session" class="plug" type="button" data-control="session" hidden>
            <span class="codicon" aria-hidden="true"></span>
          </button>
        </div>
        <div class="status-line">
          <span class="dot" id="statusDot" data-tone="neutral" aria-hidden="true"></span>
          <span class="state" id="statusText" role="status"></span>
          <span class="debugger-mark" id="debuggerMark" hidden>
            <span class="codicon" aria-hidden="true"></span><span class="label"></span>
          </span>
        </div>
        <div class="toolbar" role="toolbar" aria-label="Controller">
          <button id="compile" class="tool" type="button" title="Compile" aria-label="Compile">
            <span class="codicon codicon-tools" id="compileIcon" aria-hidden="true"></span><span class="label" id="compileLabel">Compile</span>
          </button>
          ${place("run")}${place("debug")}${place("transfer", true)}
        </div>
        <div class="speed-line" id="speedLine" hidden>
          <span class="speed-label"><span class="codicon codicon-dashboard" aria-hidden="true"></span>Simulation speed</span>
          <span class="speed-value">
            <button id="speedChange" class="speed-change" type="button" aria-describedby="speedReason">
              <span id="speedValue"></span><span class="codicon codicon-chevron-down" aria-hidden="true"></span>
            </button>
            <span id="speedReason"></span>
          </span>
        </div>
        <div class="next-line" id="nextLine"></div>
        <div class="control-message" id="controlMessage" role="status"></div>
`;

/** The script that draws the bar of a `state` message and sends a control's id when the user chooses it. */
export const CONTROLLER_BAR_SCRIPT = `
    const ICONS = ${JSON.stringify(ICONS)};
    // The bar's field of each control id that the language server names for a toolbar place.
    const FIELDS = { start: "start", stop: "stop", download: "download", onlineChange: "onlineChange" };
    let controlRevision;
    function drawControl(button, control) {
      const icon = button.querySelector(".codicon");
      const label = button.querySelector(".label");
      if (!control) {
        button.disabled = true;
        return;
      }
      button.dataset.id = control.id;
      button.disabled = !control.enabled;
      if (label) {
        label.textContent = control.label;
      }
      icon.className = "codicon " + (ICONS[control.id] || "codicon-circle-large");
      const reason = control.enabled ? "" : (control.reason || "");
      button.title = reason ? control.label + " — " + reason : control.label;
      button.setAttribute("aria-label", control.label);
      if (reason) {
        button.setAttribute("aria-description", reason);
      } else {
        button.removeAttribute("aria-description");
      }
    }
    function drawBar(bar, message) {
      document.getElementById("statusDot").dataset.tone = bar ? bar.dot : "neutral";
      document.getElementById("statusText").textContent = bar ? (bar.line || bar.state) : "";
      const mark = document.getElementById("debuggerMark");
      mark.hidden = !(bar && bar.debugger);
      if (bar && bar.debugger) {
        mark.dataset.kind = bar.debugger.kind;
        mark.querySelector(".codicon").className =
          "codicon" + (bar.debugger.kind === "breakpoint" ? " codicon-debug-pause" : "");
        mark.querySelector(".label").textContent = bar.debugger.label;
      }
      const session = document.getElementById("ctl-session");
      session.hidden = !(bar && bar.session);
      if (bar && bar.session) {
        drawControl(session, bar.session);
      }
      drawControl(document.getElementById("ctl-run"), bar ? bar[FIELDS[bar.run]] : undefined);
      drawControl(document.getElementById("ctl-debug"), bar ? bar.debug : undefined);
      drawControl(document.getElementById("ctl-transfer"), bar ? bar[FIELDS[bar.transfer]] : undefined);
      // The speed row: the speed as the button that changes it, or the speed and why it cannot change now.
      const speed = bar ? bar.speed : undefined;
      document.getElementById("speedLine").hidden = !speed;
      if (speed) {
        const change = document.getElementById("speedChange");
        document.getElementById("speedValue").textContent = speed.text || "";
        document.getElementById("speedReason").textContent = speed.reason || "";
        change.disabled = !!speed.reason;
        change.title = speed.reason || "Change simulation speed";
        change.setAttribute("aria-label", speed.text ? "Change simulation speed · " + speed.text : "Change simulation speed");
      }
      const next = document.getElementById("nextLine");
      next.textContent = bar && bar.next && !(message && message.text) ? bar.next : "";
      next.dataset.tone = bar ? bar.tone : "neutral";
      const shown = document.getElementById("controlMessage");
      shown.textContent = message && message.text ? message.text : "";
      shown.dataset.kind = message && message.text ? (message.failed ? "error" : "success") : "";
    }
    // The transfer place's label that would clip collapses to its Codicon, with the label in its tooltip, so that
    // "Online Change" never shows as "Online Ch…".
    function fitTransferLabel() {
      const button = document.getElementById("ctl-transfer");
      const label = button.querySelector(".label");
      button.classList.remove("label-clipped");
      if (label.scrollWidth > label.clientWidth + 1) {
        button.classList.add("label-clipped");
      }
    }
    window.addEventListener("resize", fitTransferLabel);
    document.querySelectorAll("[data-control]").forEach((button) => {
      button.addEventListener("click", () => {
        if (!button.disabled && button.dataset.id) {
          vscode.postMessage({ type: "control", id: button.dataset.id, controlRevision });
        }
      });
    });
`;
