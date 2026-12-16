// The controller bar as the sidebar draws it (specification 25 §6.1): the target with its location, the status line
// with Connect or Disconnect, the Program row (Start, Stop, Restart), the Transfer row (Download, Online Change), the
// project row (Compile, Debug), the speed row of a simulated target and the next-step line. Every control keeps its
// place in every state; the language server's answer says what each shows. This module holds only the bar's styles,
// markup and the script that draws an answer; the sidebar splices them into its page.

/** The Codicon of each control. */
const ICONS: Record<string, string> = {
  connect: "codicon-plug",
  disconnect: "codicon-debug-disconnect",
  start: "codicon-play",
  resume: "codicon-debug-continue",
  stop: "codicon-primitive-square",
  restart: "codicon-debug-restart",
  download: "codicon-arrow-circle-down",
  onlineChange: "codicon-zap",
  debug: "codicon-debug-alt",
  endDebug: "codicon-debug-stop",
};

export const CONTROLLER_BAR_STYLE = `
    .target-button .target-text {
      display: flex;
      flex-direction: column;
      min-width: 0;
      text-align: left;
    }
    .target-button .location {
      color: var(--trust-text-muted);
      font-size: 11px;
      line-height: 1.3;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .target-button .location:empty { display: none; }
    /* The state never breaks: without room for both, Connect or Disconnect moves under it. */
    .status-line {
      align-items: center;
      display: flex;
      flex-wrap: wrap;
      gap: 4px 7px;
      margin-top: 8px;
      min-height: 26px;
    }
    .status-line .dot {
      background: var(--trust-text-subtle);
      border-radius: 50%;
      flex: none;
      height: 8px;
      width: 8px;
    }
    .status-line .dot[data-tone="running"] { background: var(--trust-ok); }
    .status-line .dot[data-tone="paused"] { background: var(--trust-warn); }
    .status-line .dot[data-tone="faulted"] { background: var(--trust-danger); }
    .status-line .state {
      color: var(--trust-text);
      flex: 1 1 auto;
      font-size: 12px;
      font-weight: 600;
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .control-row {
      display: grid;
      gap: 5px;
      margin-top: 6px;
    }
    .control-row.three { grid-template-columns: repeat(3, minmax(0, 1fr)); }
    .control-row.two { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .control,
    .session-button {
      align-items: center;
      background: transparent;
      border: 1px solid var(--trust-border);
      border-radius: var(--trust-radius);
      color: var(--trust-text);
      cursor: pointer;
      display: inline-flex;
      font-family: var(--vscode-font-family);
      font-size: 12px;
      gap: 5px;
      justify-content: center;
      min-height: 32px;
      min-width: 0;
      padding: 5px 6px;
      transition: background var(--trust-ease), border-color var(--trust-ease), color var(--trust-ease);
      white-space: nowrap;
    }
    .session-button {
      flex: none;
      margin-left: auto;
      min-height: 26px;
      padding: 3px 8px;
    }
    .session-button[hidden] { display: none; }
    .control .codicon,
    .session-button .codicon { flex: none; font-size: 15px; }
    .control .label,
    .session-button .label {
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
    }
    .control .menu-mark { flex: none; font-size: 12px; opacity: 0.8; }
    .control.mark-clipped .menu-mark,
    .control.label-clipped .label,
    .control.label-clipped .menu-mark { display: none; }
    .control[data-primary="true"],
    .session-button[data-primary="true"] {
      background: var(--trust-action-primary-bg);
      border-color: var(--trust-action-primary-bg);
      color: var(--trust-action-primary-fg);
      font-weight: 650;
    }
    .control[data-primary="true"]:hover:not(:disabled),
    .session-button[data-primary="true"]:hover:not(:disabled) {
      background: var(--trust-action-primary-hover-bg);
      border-color: var(--trust-action-primary-hover-bg);
      color: var(--trust-action-primary-fg);
    }
    .control[data-tone="danger"] {
      border-color: color-mix(in srgb, var(--trust-danger) 58%, var(--trust-border));
      color: var(--trust-danger);
    }
    .control[data-tone="warning"] {
      border-color: color-mix(in srgb, var(--trust-warn) 58%, var(--trust-border));
      color: var(--trust-warn);
    }
    .next-line,
    .control-message {
      font-size: 11.5px;
      line-height: 1.4;
      margin-top: 8px;
    }
    .next-line { color: var(--trust-text-muted); }
    .next-line[data-tone="faulted"] { color: var(--trust-danger); }
    .next-line:empty,
    .control-message:empty { display: none; }
    .control-message[data-kind="success"] { color: var(--trust-ok); }
    .control-message[data-kind="error"] { color: var(--trust-danger); }
    @media (max-width: 245px) {
      .control .label,
      .control .menu-mark { display: none; }
      .control { padding: 5px 3px; }
    }
`;

/** A control's button: its Codicon and label, filled in by the script. */
function control(id: string, menu = false): string {
  return (
    `<button id="ctl-${id}" class="control" type="button" data-control="${id}" disabled>` +
    `<span class="codicon" aria-hidden="true"></span><span class="label"></span>` +
    (menu ? `<span class="menu-mark codicon codicon-chevron-down" aria-hidden="true"></span>` : "") +
    `</button>`
  );
}

export const CONTROLLER_BAR_MARKUP = `
        <div class="target-label">Target</div>
        <button id="targetButton" class="target-button" type="button">
          <span class="target-text">
            <span class="value" id="targetValue">Simulator</span>
            <span class="location" id="targetLocation"></span>
          </span>
          <span class="codicon codicon-chevron-down" aria-hidden="true"></span>
        </button>
        <div class="status-line">
          <span class="dot" id="statusDot" data-tone="neutral" aria-hidden="true"></span>
          <span class="state" id="statusText" role="status"></span>
          <button id="ctl-session" class="session-button" type="button" data-control="session" hidden>
            <span class="codicon" aria-hidden="true"></span><span class="label"></span>
          </button>
        </div>
        <div class="control-row three" role="group" aria-label="Program">
          ${control("start")}${control("stop")}${control("restart", true)}
        </div>
        <div class="control-row two" role="group" aria-label="Transfer">
          ${control("download")}${control("onlineChange")}
        </div>
        <div class="control-row two" role="group" aria-label="Project and debugger">
          <button id="compile" class="control" type="button" title="Compile project">
            <span class="codicon codicon-tools" id="compileIcon" aria-hidden="true"></span><span class="label" id="compileLabel">Compile</span>
          </button>
          ${control("debug")}
        </div>
        <div class="speed-line" id="speedLine" hidden><span id="speedText"></span><button id="speedChange" class="speed-change" type="button">Change…</button></div>
        <div class="next-line" id="nextLine"></div>
        <div class="control-message" id="controlMessage" role="status"></div>
`;

/** The script that draws the bar of a `state` message and sends a control's id when the user chooses it. */
export const CONTROLLER_BAR_SCRIPT = `
    const ICONS = ${JSON.stringify(ICONS)};
    const SLOTS = ["start", "stop", "restart", "download", "onlineChange", "debug"];
    const BAR_FIELDS = { start: "start", stop: "stop", restart: "restart", download: "download", onlineChange: "onlineChange", debug: "debug" };
    function drawControl(button, control) {
      const icon = button.querySelector(".codicon:not(.menu-mark)");
      const label = button.querySelector(".label");
      if (!control) {
        button.disabled = true;
        return;
      }
      button.dataset.id = control.id;
      button.disabled = !control.enabled;
      button.dataset.primary = String(control.enabled && control.primary);
      label.textContent = control.label;
      icon.className = "codicon " + (ICONS[control.id] || "codicon-circle-large");
      const reason = control.enabled ? "" : (control.reason || "");
      const title = reason ? control.label + " — " + reason : control.label;
      button.title = title;
      if (reason) {
        button.setAttribute("aria-description", reason);
      } else {
        button.removeAttribute("aria-description");
      }
    }
    function drawBar(bar, message) {
      document.getElementById("targetLocation").textContent = bar ? (bar.location || "") : "";
      document.getElementById("statusDot").dataset.tone = bar ? bar.tone : "neutral";
      document.getElementById("statusText").textContent = bar ? bar.state : "";
      const session = document.getElementById("ctl-session");
      session.hidden = !(bar && bar.session);
      if (bar && bar.session) {
        drawControl(session, bar.session);
      }
      for (const slot of SLOTS) {
        drawControl(document.getElementById("ctl-" + slot), bar ? bar[BAR_FIELDS[slot]] : undefined);
      }
      const next = document.getElementById("nextLine");
      next.textContent = bar && bar.next && !(message && message.text) ? bar.next : "";
      next.dataset.tone = bar ? bar.tone : "neutral";
      const shown = document.getElementById("controlMessage");
      shown.textContent = message && message.text ? message.text : "";
      shown.dataset.kind = message && message.text ? (message.failed ? "error" : "success") : "";
    }
    document.querySelectorAll("[data-control]").forEach((button) => {
      button.addEventListener("click", () => {
        if (!button.disabled && button.dataset.id) {
          vscode.postMessage({ type: "control", id: button.dataset.id });
        }
      });
    });
`;
