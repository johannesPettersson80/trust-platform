import { affectsTrustConfiguration } from "./configuration";
import * as vscode from "vscode";

import { runtimeLifecycleService } from "./runtimeLifecycle";
import { selectRunTarget } from "./runTargetSelection";
import { getSelectedRuntimeId, onDidChangeSelectedRuntime } from "./selectedRuntime";
import { CHECK_PROGRAM_COMMAND, onDidCheckProgram } from "./checkProgram";
import { onDidDebugReload } from "./debug";
import { projectRequest } from "./projectRequest";
import {
  compileGate,
  type CompileGate,
  type CompileGateState,
  type ValidityLine,
} from "./compileGate";
import {
  summarizeCheck,
  type CheckProgramResponse,
} from "./checkProgramModel";
import {
  controllerModel,
  displayProjectName,
  type ControllerControl,
  type ControllerView,
  type ControlOrigin,
} from "./controllerBar";
import { performControl, type ControlHooks, type ControlOutcome } from "./controllerActions";
import { CONTROLLER_BAR_MARKUP, CONTROLLER_BAR_SCRIPT, CONTROLLER_BAR_STYLE } from "./controllerBarView";
import { onDidChangeSimulationSpeed } from "./simulationSpeed";
import { getWorkspaceProjectState } from "./workspaceProject";

// The ONE truST sidebar (WebviewView `trust.home`). It keeps one fixed layout:
//   • No project open  → Examples-first onboarding; no transport controls.
//   • Project open     → project label, then the controller bar of the selected target (specification 25 §6.1:
//                        the language server's answer, drawn by controllerBarView), then the truST destinations.
// Target selection is select-only (no Add/Connect sentinel).

type CompileState =
  | { readonly kind: "unknown" }
  | { readonly kind: "dirty" }
  | { readonly kind: "clean"; readonly summary: string }
  | { readonly kind: "failed"; readonly summary: string; readonly report: CheckProgramResponse };

type ButtonTone = "neutral" | "primary" | "success" | "warning" | "danger" | "disabled";
type ButtonVariant = "outline" | "filled";

interface SidebarButtonState {
  readonly state: string;
  readonly label: string;
  readonly title: string;
  readonly icon: string;
  readonly tone: ButtonTone;
  readonly variant: ButtonVariant;
  readonly enabled: boolean;
}

class TrustHomeProvider implements vscode.WebviewViewProvider {
  static readonly viewType = "trust.home";

  private view?: vscode.WebviewView;
  /** Only the revision crosses the webview boundary. The session handle stays here. */
  private drawn?: ControllerView;
  private controlRevision = 0;
  // "Update running simulation" (sim-only): true once an .st/.pou file is saved after Start, cleared only after a
  // confirmed successful Apply.
  // This is honest save-based change detection — never claim "changed" without an actual save.
  private sourceChanged = false;
  /** The outcome of the last control, shown under the bar until the next control or another target is selected. */
  private controlMessage: { readonly text: string; readonly failed: boolean; readonly target: string } | undefined;
  private compileState: CompileState = { kind: "unknown" };

  constructor(private readonly context: vscode.ExtensionContext) {
    this.context.subscriptions.push(
      onDidCheckProgram((result) => {
        this.setCompileState(result);
        void this.render();
      })
    );
    this.context.subscriptions.push(
      onDidDebugReload(async (result) => {
        if (result.ok) {
          this.sourceChanged = false;
          this.show({ message: "Running simulation updated.", failed: false });
        } else if (this.sourceChanged) {
          this.show({
            message: `Update failed: ${reloadFailureMessage(result, (await compileGate()).validity)}`,
            failed: true,
          });
        }
        void this.render();
      })
    );
    this.context.subscriptions.push(
      onDidChangeSelectedRuntime(() => {
        if (this.drawn?.selectionId !== getSelectedRuntimeId()) {
          this.bindControls(undefined);
          void this.render();
        }
      }),
      controllerModel.onDidChange((view) => {
        // Retire controls immediately, even while the next render waits on the compile gate.
        this.bindControls(view);
        void this.render();
      })
    );
  }

  /** A redraw of the same controller must not swallow a click in flight. */
  private bindControls(view: ControllerView | undefined): void {
    const old = this.drawn;
    if (
      old?.selectionId !== view?.selectionId ||
      old?.targets.selected.id !== view?.targets.selected.id ||
      old?.target.owner !== view?.target.owner ||
      old?.target.endpoint !== view?.target.endpoint ||
      old?.target.folder !== view?.target.folder ||
      JSON.stringify(old?.expected) !== JSON.stringify(view?.expected) ||
      old?.targets.selected.controller?.simulatorSessionId !== view?.targets.selected.controller?.simulatorSessionId
    ) {
      this.controlRevision++;
    }
    this.drawn = view;
  }

  private currentControls(revision: unknown): boolean {
    return revision === this.controlRevision && this.drawn?.selectionId === getSelectedRuntimeId();
  }

  /** Shows a control's outcome under the bar, for the target selected now. */
  private show(outcome: ControlOutcome | undefined): void {
    const target = controllerModel.current()?.targets.selected.id ?? "";
    this.controlMessage = outcome?.message ? { text: outcome.message, failed: outcome.failed, target } : undefined;
  }

  markSourceChanged(): void {
    this.sourceChanged = true;
    if (this.compileState.kind === "clean" || this.compileState.kind === "failed") {
      this.compileState = { kind: "dirty" };
    }
    void this.render();
  }

  resolveWebviewView(webviewView: vscode.WebviewView): void {
    this.view = webviewView;
    webviewView.webview.options = {
      enableScripts: true,
      localResourceRoots: [this.context.extensionUri],
    };
    webviewView.webview.html = this.html(webviewView.webview);
    webviewView.webview.onDidReceiveMessage((message) => {
      void this.onMessage(message);
    });
    webviewView.onDidChangeVisibility(() => {
      if (webviewView.visible) {
        void this.render();
      }
    });
    void this.render();
  }

  refresh(): void {
    void this.render();
  }

  private async render(): Promise<void> {
    if (!this.view) {
      return;
    }
    const workspaceState = await getWorkspaceProjectState();
    const projectOpen = workspaceState.kind === "trust";
    const gate = await compileGate(this.gateState());
    // The bar's rules take in the compile gate and a saved change for the Simulator's update (§6.6, §6.3).
    controllerModel.setGate(gate.reasons);
    controllerModel.setSavedChange(this.sourceChanged);
    const view = controllerModel.current();
    const selected = view?.targets.selected;
    if (this.controlMessage && this.controlMessage.target !== (selected?.id ?? "")) {
      this.controlMessage = undefined;
    }
    this.bindControls(view);
    void this.view.webview.postMessage({
      type: "state",
      controlRevision: this.controlRevision,
      projectOpen,
      workspaceKind: workspaceState.kind,
      workspaceName: displayProjectName(workspaceState.folder?.name ?? ""),
      workspaceIssue: workspaceState.issue ?? "",
      // The selection the bar is drawn for (§5.1), and the bar (§6.1).
      options: view?.targets.options ?? [],
      selectedId: selected?.id ?? "",
      selected: selected ? { ...selected, controller: undefined } : null,
      bar: view?.bar ?? null,
      message: this.controlMessage
        ? { text: this.controlMessage.text, failed: this.controlMessage.failed }
        : view?.error
          ? { text: view.error, failed: true }
          : null,
      compile: compileButtonState(this.compileState, gate),
    });
  }

  private async onMessage(message: unknown): Promise<void> {
    if (!isRecord(message)) {
      return;
    }
    switch (message.type) {
      case "ready":
        await this.render();
        return;
      case "select":
        await this.onSelect(String(message.id ?? ""));
        return;
      case "changeSpeed":
        if (!this.currentControls(message.controlRevision)) return;
        await vscode.commands.executeCommand("trust-lsp.simulation.speed");
        return;
      case "chooseTarget":
        await this.chooseTarget();
        return;
      case "compile":
        await this.compileProject();
        return;
      case "control":
        if (!this.currentControls(message.controlRevision)) return;
        await this.control(String(message.id ?? ""));
        return;
      // No-project welcome
      case "createProject":
        await this.createProjectFromWelcome();
        return;
      case "openProject":
        await vscode.commands.executeCommand("workbench.action.files.openFolder");
        return;
      case "startExample":
        await vscode.commands.executeCommand("trust.examples.start");
        return;
      case "navDevices":
        await vscode.commands.executeCommand("trust-lsp.networkCanvas.open");
        return;
      case "navHmiBuilder":
        await vscode.commands.executeCommand("trust-lsp.hmiBuilder.open");
        return;
      case "navControlStudio":
        await vscode.commands.executeCommand("trust-lsp.controlStudio.open");
        return;
      case "navLibraries":
        await vscode.commands.executeCommand("trust-lsp.libraries.open");
        return;
      case "navLiveValues":
        await vscode.commands.executeCommand("trust-lsp.debug.openIoPanel");
        return;
      default:
        return;
    }
  }

  private async createProjectFromWelcome(): Promise<void> {
    const workspaceState = await getWorkspaceProjectState();
    if (workspaceState.kind === "nonTrust" && workspaceState.folder) {
      await vscode.commands.executeCommand("trust-lsp.newProject", {
        targetUri: workspaceState.folder.uri,
        openWorkspace: false,
      });
      await this.render();
      return;
    }
    await vscode.commands.executeCommand("trust-lsp.newProject");
  }

  private async onSelect(id: string): Promise<void> {
    if (id) {
      // The language server names the endpoint that selecting the target points the runtime settings at.
      await controllerModel.refresh();
      const options = controllerModel.current()?.targets.options ?? [];
      await selectRunTarget(id, options.find((option) => option.id === id)?.runEndpoint);
    }
    this.controlMessage = undefined;
    await controllerModel.refresh();
    await this.render();
  }

  private async chooseTarget(): Promise<void> {
    await controllerModel.refresh();
    const targets = controllerModel.current()?.targets;
    if (!targets) {
      return;
    }
    const { options, selected } = targets;
    const items: Array<vscode.QuickPickItem & { id?: string }> = [];
    for (const group of [
      { label: "Simulator", kind: "simulator" },
      { label: "Managed on this computer", kind: "local" },
      // A runtime we connect to may run on this computer too (started outside VS Code).
      { label: "Runtime you connect to", kind: "remote" },
    ] as const) {
      const groupOptions = options.filter((option) => option.kind === group.kind);
      if (!groupOptions.length) {
        continue;
      }
      items.push({ label: group.label, kind: vscode.QuickPickItemKind.Separator });
      for (const option of groupOptions) {
        items.push({
          id: option.id,
          label: option.label,
          description: option.id === selected.id ? "selected" : undefined,
        });
      }
    }
    const pick = await vscode.window.showQuickPick(items, {
      title: "Target",
      placeHolder: "Choose where truST should run or connect",
    });
    if (pick?.id) {
      await this.onSelect(pick.id);
    }
  }

  private async compileProject(): Promise<void> {
    const result = await vscode.commands.executeCommand<CheckProgramResponse | undefined>(
      CHECK_PROGRAM_COMMAND
    );
    if (result) {
      this.setCompileState(result);
    }
    await this.render();
  }

  private setCompileState(result: CheckProgramResponse): void {
    this.compileState = result.ok
      ? { kind: "clean", summary: compileSummary(result) }
      : { kind: "failed", summary: compileSummary(result), report: result };
  }

  /** The last Compile as the gates read it (`trust-lsp.compileGate`). */
  private gateState(): CompileGateState {
    return this.compileState.kind === "failed"
      ? { kind: "failed", report: this.compileState.report }
      : { kind: this.compileState.kind };
  }

  private async showWarning(
    message: string,
    ...items: string[]
  ): Promise<string | undefined> {
    if (this.context.extensionMode === vscode.ExtensionMode.Test) {
      return undefined;
    }
    try {
      return await vscode.window.showWarningMessage(message, ...items);
    } catch {
      return undefined;
    }
  }

  /** Runs a toolbar action, a restart selected from the side panel's title menu, or a control that Devices &
   * Connections asks for. */
  async control(id: string, origin?: ControlOrigin): Promise<ControlOutcome | undefined> {
    // Do not wait for the compile gate's language-server read before dispatching Stop.
    this.controlMessage = undefined;
    void this.render();
    const outcome = await performControl(this.context, id, this.hooks(origin), this.drawn);
    this.show(outcome);
    await this.render();
    return outcome;
  }

  private hooks(origin?: ControlOrigin): ControlHooks {
    const revision = this.controlRevision;
    return {
      origin,
      confirm: async (question, action) => (await this.ask(question, action)) === action,
      pick: (control) => this.pick(control),
      offer: (message, actions) => this.showWarning(message, ...actions),
      startSimulator: () => this.startSimulator(revision, origin),
      updateSimulator: () => this.applyChanges(),
    };
  }

  /** A modal question with its one action. */
  private ask(question: string, action: string): Thenable<string | undefined> {
    return vscode.window.showWarningMessage(question, { modal: true }, action);
  }

  /** The menu of `control`, such as Restart's warm and cold restarts. */
  private async pick(control: ControllerControl): Promise<ControllerControl | undefined> {
    const items = (control.items ?? []).map((item) => ({
      label: item.label,
      detail: item.enabled ? item.confirm : item.reason,
      item,
    }));
    return (await vscode.window.showQuickPick(items, { title: control.label }))?.item;
  }

  /** The Simulator's Start: Compile, then the launch with the saved project (§6.5), then Live Values. With `origin`,
   * Devices & Connections asked for it: the project it shows starts, the user stays there, and a failure is told
   * there. */
  private async startSimulator(revision: number, origin?: ControlOrigin): Promise<ControlOutcome | undefined> {
    if (!this.currentControls(revision)) return undefined;
    const compile = await vscode.commands.executeCommand<CheckProgramResponse | undefined>(CHECK_PROGRAM_COMMAND, {
      project: origin?.project,
      quiet: origin !== undefined,
    });
    if (!this.currentControls(revision)) return undefined;
    if (compile) {
      this.setCompileState(compile);
      const kept = await projectRequest<{ told: boolean }>("trust-lsp.runTargets", {
        action: "simulatorChecked",
        project: compile.project,
        check: compile,
      });
      if (!compile.ok) {
        const summary = compileSummary(compile);
        if (origin === undefined) {
          void this.showWarning(summary);
        }
        return { message: summary, failed: true, told: kept.ok && kept.told };
      }
    }
    // A failed start is the lifecycle's failure, which the bar shows while the Simulator stays stopped (§6.1).
    const result = await runtimeLifecycleService.startLocalSimulator(compile?.project);
    if (!result.ok) {
      return origin === undefined ? undefined : { message: result.failure.message, failed: true, told: true };
    }
    // A fresh Start compiles the saved source: nothing waits for an update (§6.3).
    this.sourceChanged = false;
    if (!origin) {
      void vscode.commands.executeCommand("trust-lsp.debug.openIoPanel");
    }
    return undefined;
  }

  /** The Simulator's Online Change: the update of the running simulation (§6.3). */
  private async applyChanges(): Promise<ControlOutcome> {
    const result = await vscode.commands.executeCommand<unknown>("trust-lsp.debug.reload");
    if (isReloadSuccess(result)) {
      this.sourceChanged = false;
      return { message: "Running simulation updated.", failed: false };
    }
    this.sourceChanged = true;
    return { message: `Update failed: ${reloadFailureMessage(result, (await compileGate()).validity)}`, failed: true };
  }

  private html(webview: vscode.Webview): string {
    const nonce = makeNonce();
    const themeUri = webview.asWebviewUri(
      vscode.Uri.joinPath(this.context.extensionUri, "src", "webview", "theme.css")
    );
    const codiconsUri = webview.asWebviewUri(
      vscode.Uri.joinPath(
        this.context.extensionUri,
        "node_modules",
        "@vscode",
        "codicons",
        "dist",
        "codicon.css"
      )
    );
    const csp = `default-src 'none'; style-src ${webview.cspSource} 'unsafe-inline'; font-src ${webview.cspSource}; script-src 'nonce-${nonce}';`;
    return `<!DOCTYPE html>
	<html lang="en">
	<head>
	<meta charset="UTF-8" />
  <meta http-equiv="Content-Security-Policy" content="${csp}" />
	<meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <link rel="stylesheet" href="${themeUri}" />
  <link rel="stylesheet" href="${codiconsUri}" />
	<style>
	  * { box-sizing: border-box; }
	  body {
      margin: 0;
      padding: 10px 11px;
      font-family: var(--vscode-font-family);
      color: var(--trust-text);
      background: var(--vscode-sideBar-background, var(--trust-canvas));
    }
    .top {
      border-bottom: 1px solid var(--trust-border);
      padding-bottom: 10px;
      margin-bottom: 8px;
    }
    .project-name {
      color: var(--trust-text);
      font-size: 13px;
      font-weight: 700;
      line-height: 1.25;
      margin-bottom: 8px;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .project-identity {
      align-items: center;
      display: flex;
      gap: 6px;
      margin-bottom: 8px;
      min-width: 0;
    }
    .project-identity__icon {
      color: var(--trust-text-muted);
      flex: none;
      font-size: 14px;
    }
    .project-identity .project-name {
      font-weight: 600;
      margin-bottom: 0;
      min-width: 0;
    }
    .hint {
      color: var(--trust-text-muted);
      font-size: 11.5px;
      line-height: 1.4;
      margin: 0 0 9px;
    }
    button {
      font-family: var(--vscode-font-family);
    }
    .primary-start,
    .secondary-start,
    .target-button,
    .nav-button {
      border-radius: var(--trust-radius);
      cursor: pointer;
      min-width: 0;
      transition: background var(--trust-ease), border-color var(--trust-ease), color var(--trust-ease);
    }
    .primary-start,
    .secondary-start {
      align-items: center;
      display: flex;
      justify-content: center;
      min-height: 31px;
      width: 100%;
      margin-top: 7px;
      padding: 7px 9px;
      font-size: 12px;
      font-weight: 650;
    }
    .primary-start {
      background: var(--trust-action-primary-bg);
      border: 1px solid var(--trust-action-primary-bg);
      color: var(--trust-action-primary-fg);
    }
    .secondary-start {
      background: transparent;
      border: 1px solid var(--trust-border);
      color: var(--trust-text);
    }
    .target-label {
      color: var(--trust-text-muted);
      font-size: 10px;
      font-weight: 750;
      letter-spacing: 0.5px;
      margin: 0 0 4px;
      text-transform: uppercase;
    }
    .target-button {
      align-items: center;
      background: var(--trust-surface);
      border: 1px solid var(--trust-border);
      color: var(--trust-text);
      display: flex;
      gap: 7px;
      justify-content: space-between;
      min-height: 30px;
      padding: 6px 8px;
      width: 100%;
    }
    .target-button .value {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    button:hover:not(:disabled) {
      background: var(--trust-selected-bg);
      border-color: var(--trust-accent);
    }
    .primary-start:hover:not(:disabled) {
      background: var(--trust-action-primary-hover-bg);
      border-color: var(--trust-action-primary-hover-bg);
      color: var(--trust-action-primary-fg);
    }
    button:disabled {
      color: var(--trust-text-subtle);
      cursor: not-allowed;
      opacity: 0.62;
    }
    .nav {
      display: flex;
      flex-direction: column;
      gap: 3px;
    }
    .nav-button {
      align-items: center;
      background: transparent;
      border: 1px solid transparent;
      color: var(--trust-text);
      display: flex;
      gap: 8px;
      min-height: 31px;
      padding: 6px 7px;
      text-align: left;
      width: 100%;
    }
    .nav-button .nav-icon {
      color: var(--trust-text-muted);
      flex: 0 0 auto;
      text-align: center;
      width: 18px;
    }
    .nav-button:disabled {
      color: var(--trust-text-subtle);
      opacity: 0.72;
    }
    .nav-button:hover:not(:disabled) {
      background: var(--trust-selected-bg);
      border-color: var(--trust-border);
    }
    .disabled-reason {
      color: var(--trust-text-subtle);
      font-size: 10.5px;
      line-height: 1.25;
      margin: -1px 0 4px 26px;
    }
${CONTROLLER_BAR_STYLE}
	  .hidden { display: none; }
	</style>
	</head>
	<body>
	  <!-- No project open: same sidebar shell, onboarding top region only. -->
	  <section id="welcome" class="hidden">
      <div class="top">
        <div class="project-name" id="welcomeTitle">No project</div>
        <p class="hint" id="welcomeText">Start with a runnable example, create a blank project, or open an existing folder.</p>
        <button id="startExample" class="primary-start">▦ Start from example</button>
        <button id="createProject" class="secondary-start">+ Create project</button>
        <button id="openProject" class="secondary-start">Open project</button>
      </div>
      <nav class="nav" aria-label="truST destinations disabled until a project is open">
        <button class="nav-button" disabled><span class="nav-icon codicon codicon-server-environment" aria-hidden="true"></span><span>Devices &amp; Connections</span></button>
        <div class="disabled-reason">Open a project to use this.</div>
        <button class="nav-button" disabled><span class="nav-icon codicon codicon-device-desktop" aria-hidden="true"></span><span>HMI</span></button>
        <div class="disabled-reason">Open a project to use this.</div>
        <button class="nav-button" disabled><span class="nav-icon codicon codicon-graph-line" aria-hidden="true"></span><span>Control Studio</span></button>
        <div class="disabled-reason">Open a project to use this.</div>
        <button class="nav-button" disabled><span class="nav-icon codicon codicon-pulse" aria-hidden="true"></span><span>Live Values</span></button>
        <div class="disabled-reason">Start a project to watch values.</div>
        <button class="nav-button" disabled><span class="nav-icon codicon codicon-library" aria-hidden="true"></span><span>Libraries</span></button>
        <div class="disabled-reason">Open a project to use this.</div>
      </nav>
	  </section>

	  <!-- Project open: compact action surface + visible truST destinations. -->
	  <section id="project" class="hidden">
      <div class="top">
        <div class="project-identity" title="Current truST project">
          <span class="codicon codicon-root-folder-opened project-identity__icon" aria-hidden="true"></span>
          <div class="project-name" id="projectName">Project</div>
        </div>
${CONTROLLER_BAR_MARKUP}      </div>

      <nav class="nav" aria-label="truST destinations">
        <button class="nav-button" id="navDevices"><span class="nav-icon codicon codicon-server-environment" aria-hidden="true"></span><span>Devices &amp; Connections</span></button>
        <button class="nav-button" id="navHmiBuilder" title="Open the project's screens in the HMI Builder"><span class="nav-icon codicon codicon-device-desktop" aria-hidden="true"></span><span>HMI</span></button>
        <button class="nav-button" id="navControlStudio"><span class="nav-icon codicon codicon-graph-line" aria-hidden="true"></span><span>Control Studio</span></button>
        <button class="nav-button" id="navLiveValues"><span class="nav-icon codicon codicon-pulse" aria-hidden="true"></span><span>Live Values</span></button>
        <button class="nav-button" id="navLibraries"><span class="nav-icon codicon codicon-library" aria-hidden="true"></span><span>Libraries</span></button>
      </nav>
	  </section>
	<script nonce="${nonce}">
	  const vscode = acquireVsCodeApi();
	  const welcomeEl = document.getElementById("welcome");
	  const projectEl = document.getElementById("project");
	  const welcomeTitle = document.getElementById("welcomeTitle");
	  const welcomeText = document.getElementById("welcomeText");
	  const createProjectEl = document.getElementById("createProject");
    const projectNameEl = document.getElementById("projectName");
    const targetButton = document.getElementById("targetButton");
    const targetValue = document.getElementById("targetValue");
    const speedChange = document.getElementById("speedChange");
    const compileEl = document.getElementById("compile");
    const compileIcon = document.getElementById("compileIcon");
    const compileLabel = document.getElementById("compileLabel");

	  function post(type) { return () => vscode.postMessage({ type }); }
${CONTROLLER_BAR_SCRIPT}
    function setCompile(view) {
      compileEl.disabled = !view.enabled;
      compileEl.title = view.title;
      compileEl.dataset.state = view.state;
      compileEl.dataset.tone = view.tone;
      compileLabel.textContent = view.label;
      compileEl.setAttribute("aria-label", view.label);
      compileIcon.className = "codicon " + view.icon;
    }
    targetButton.addEventListener("click", post("chooseTarget"));
    speedChange.addEventListener("click", () => vscode.postMessage({ type: "changeSpeed", controlRevision }));
    compileEl.addEventListener("click", post("compile"));
	  createProjectEl.addEventListener("click", post("createProject"));
	  document.getElementById("openProject").addEventListener("click", post("openProject"));
	  document.getElementById("startExample").addEventListener("click", post("startExample"));
	  document.getElementById("navDevices").addEventListener("click", post("navDevices"));
	  document.getElementById("navHmiBuilder").addEventListener("click", post("navHmiBuilder"));
	  document.getElementById("navControlStudio").addEventListener("click", post("navControlStudio"));
	  document.getElementById("navLibraries").addEventListener("click", post("navLibraries"));
	  document.getElementById("navLiveValues").addEventListener("click", post("navLiveValues"));

  window.addEventListener("message", (event) => {
    const msg = event.data;
    if (!msg || msg.type !== "state") { return; }
	    welcomeEl.classList.toggle("hidden", msg.projectOpen);
	    projectEl.classList.toggle("hidden", !msg.projectOpen);
	    if (!msg.projectOpen) {
	      if (msg.workspaceKind === "malformed") {
	        const name = msg.workspaceName ? "“" + msg.workspaceName + "”" : "This folder";
	        welcomeTitle.textContent = "Project needs repair";
	        welcomeText.textContent = name + " looks like a truST project, but its project settings file cannot be read. Fix the settings file, open another project, or start from an example.";
	        createProjectEl.textContent = "+ Create project";
	      } else if (msg.workspaceKind === "nonTrust") {
	        const name = msg.workspaceName ? "“" + msg.workspaceName + "”" : "This folder";
	        welcomeTitle.textContent = "No truST project";
	        welcomeText.textContent = name + " does not contain a truST project yet. Initialize it here, open an existing project, or start from an example.";
	        createProjectEl.textContent = "Initialize truST here";
	      } else {
	        welcomeTitle.textContent = "No project";
	        welcomeText.textContent = "Start with a runnable example, create a blank project, or open an existing folder.";
	        createProjectEl.textContent = "+ Create project";
	      }
	      return;
	    }

      projectNameEl.textContent = msg.workspaceName || "truST project";
      projectNameEl.title = msg.workspaceName || "truST project";
      const targetLabel = msg.selected ? msg.selected.label : "Simulator";
      targetValue.textContent = targetLabel;
      targetButton.title = "Target: " + targetLabel + (msg.bar && msg.bar.location ? " — " + msg.bar.location : "");
      setCompile(msg.compile);
      controlRevision = msg.controlRevision;
      drawBar(msg.bar, msg.message);
      fitTransferLabel();
	  });

  vscode.postMessage({ type: "ready" });
</script>
</body>
</html>`;
  }
}

let registered: TrustHomeProvider | undefined;

/** Runs a control of the selected target's bar for another view, by the side panel's own way: the same questions,
 * the same Compile before a start, and the same words afterwards. The user stays in that view, and the control acts for
 * the project and the runtime that it shows. */
export async function runControllerControl(id: string, origin: ControlOrigin): Promise<ControlOutcome | undefined> {
  return registered?.control(id, origin);
}

export function registerTrustHome(context: vscode.ExtensionContext): void {
  const provider = new TrustHomeProvider(context);
  registered = provider;
  context.subscriptions.push(
    vscode.commands.registerCommand("trust-lsp.openSettings", () =>
      vscode.commands.executeCommand(
        "workbench.action.openSettings",
        "@ext:trust-platform.trust-lsp"
      )
    )
  );
  context.subscriptions.push(
    vscode.commands.registerCommand("trust-lsp.visual.newDiagram", () =>
      newDiagramMenu()
    )
  );
  // The bar's Restart menu in the side panel's title menu, as CODESYS has its resets in its Online menu (specification
  // 25 §6.1): available exactly when the language server's Restart is.
  context.subscriptions.push(
    vscode.commands.registerCommand("trust-lsp.controller.warmRestart", () => provider.control("warmRestart")),
    vscode.commands.registerCommand("trust-lsp.controller.coldRestart", () => provider.control("coldRestart")),
    controllerModel.onDidChange(updateRestartAvailable)
  );
  context.subscriptions.push(
    vscode.window.registerWebviewViewProvider(
      TrustHomeProvider.viewType,
      provider,
      { webviewOptions: { retainContextWhenHidden: true } }
    )
  );
  // The controller model follows the lifecycle, the shared selection and the managed runtimes, and draws the sidebar
  // when the bar changes (constructor). A speed change (Simulation Speed… or Change…) updates the speed row.
  context.subscriptions.push(
    onDidChangeSimulationSpeed(() => void controllerModel.refresh())
  );
  context.subscriptions.push(
    vscode.workspace.onDidChangeConfiguration((event) => {
      if (affectsTrustConfiguration(event, "runtime.fleetEndpoints")) {
        void controllerModel.refresh();
      }
    })
  );
  // The two sidebar states (no-project vs project-open) flip when folders open/close or a
  // trust-lsp.toml appears/disappears, and the validity line tracks diagnostics.
  context.subscriptions.push(
    vscode.workspace.onDidChangeWorkspaceFolders(() => provider.refresh())
  );
  const projectWatcher = vscode.workspace.createFileSystemWatcher("**/trust-lsp.toml");
  projectWatcher.onDidCreate(() => provider.refresh());
  projectWatcher.onDidDelete(() => provider.refresh());
  context.subscriptions.push(projectWatcher);
  context.subscriptions.push(
    vscode.languages.onDidChangeDiagnostics(() => provider.refresh())
  );
  // Saving an ST source while the sim runs enables the sim-only update action.
  context.subscriptions.push(
    vscode.workspace.onDidSaveTextDocument((doc) => {
      if (/\.(st|pou)$/i.test(doc.uri.fsPath)) {
        provider.markSourceChanged();
      }
    })
  );
}

function compileButtonState(
  state: CompileState,
  gate: CompileGate
): SidebarButtonState {
  const diagnostics = gate.validity;
  if (!diagnostics.ok) {
    return {
      state: "diagnostics-failed",
      label: `Compile ${diagnostics.errors}`,
      title: diagnostics.label,
      icon: "codicon-error",
      tone: "danger",
      variant: "outline",
      enabled: true,
    };
  }
  switch (state.kind) {
    case "clean":
      return {
        state: "clean",
        label: "Compile",
        title: state.summary,
        icon: "codicon-check",
        tone: "neutral",
        variant: "outline",
        enabled: true,
      };
    case "failed":
      return {
        state: "failed",
        label: `Compile ${gate.compile?.errors ?? 1}`,
        title: state.summary,
        icon: "codicon-error",
        tone: "danger",
        variant: "outline",
        enabled: true,
      };
    case "dirty":
      return {
        state: "dirty",
        label: "Compile",
        title: "Source changed — compile again.",
        icon: "codicon-warning",
        tone: "warning",
        variant: "outline",
        enabled: true,
      };
    case "unknown":
    default:
      return {
        state: "unknown",
        label: "Compile",
        title: "Compile the project and show Problems if it fails.",
        icon: "codicon-tools",
        tone: "neutral",
        variant: "outline",
        enabled: true,
      };
  }
}

function compileSummary(response: CheckProgramResponse): string {
  return summarizeCheck(response);
}

async function newDiagramMenu(): Promise<void> {
  const pick = await vscode.window.showQuickPick(
    [
      { label: "UML Statechart", command: "trust-lsp.statechart.new" },
      { label: "Blockly program", command: "trust-lsp.blockly.new" },
      { label: "Ladder Logic", command: "trust-lsp.ladder.new" },
      { label: "Sequential Function Chart (SFC)", command: "trust-lsp.sfc.new" },
    ],
    { title: "truST — New diagram", placeHolder: "Choose a visual editor" }
  );
  if (pick) {
    await vscode.commands.executeCommand(pick.command);
  }
}


function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isReloadSuccess(value: unknown): boolean {
  return isRecord(value) && value.ok === true;
}

function reloadFailureMessage(value: unknown, validity: ValidityLine): string {
  if (isRecord(value) && value.gated === true && typeof value.message === "string" && value.message.trim()) {
    return value.message;
  }
  if (!validity.ok) {
    return "Fix the errors shown in Problems, then try again.";
  }
  // The debug adapter answers a failed reload with its summary (specification 25 §6.3).
  if (isRecord(value) && typeof value.message === "string" && value.message.trim()) {
    return value.message.trim();
  }
  return "Update did not report success. Keep the simulator running, fix any compile errors, and try again.";
}

function makeNonce(): string {
  const chars =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
  let nonce = "";
  for (let i = 0; i < 32; i += 1) {
    nonce += chars.charAt(Math.floor(Math.random() * chars.length));
  }
  return nonce;
}

/** Whether Warm Restart and Cold Restart can run, as their context key last said; unset, it is false. */
let restartAvailable = false;

/** Sets whether Warm Restart and Cold Restart can run, when it changed: the language server's Restart of the selected
 * target's bar. */
function updateRestartAvailable(): void {
  const available = controllerModel.current()?.bar?.restart.enabled === true;
  if (available !== restartAvailable) {
    restartAvailable = available;
    void vscode.commands.executeCommand("setContext", "trust-lsp.controller.restartAvailable", available);
  }
}
