// The Devices & Connections panel in VS Code (specification 25 §5.11). It carries the panel's
// questions to the language server with what only VS Code knows (`facts.ts`), carries out what Rust
// asks of VS Code (`effects.ts`), and keeps how the user arranged each project. It holds no rule of
// a device, a runtime or a project.

import { randomUUID } from "crypto";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";

import { onDidChangeInstallations } from "../computerInstall";
import { controllerModel } from "../controllerBar";
import { onDidChangeManagedRuntimes } from "../localRuntime";
import { onDidChangeRuntimeLabels } from "../runtimeLabels";
import { onDidChangeTransitions } from "../runtimeTransitions";
import { setControlAuthToken } from "../runtimeAuth";
import { runtimeLifecycleService } from "../runtimeLifecycle";
import { onDidChangeSelectedRuntime } from "../selectedRuntime";
import { onDidChangeToolchainInstall } from "../toolchain";
import { Effects, type HostEffect } from "./effects";
import { type EquipmentFocus, EquipmentPane } from "./equipment";
import { hostFacts } from "./facts";
import { pageHtml } from "./page";
import { Replies, type Reply } from "./replies";

export const DEVICES_PANEL_COMMAND = "trust-lsp.networkCanvas.open";
const VIEW_TYPE = "trust-network-canvas";
const CLOSE_COMMAND = "trust-lsp.devicesClose";
const MEMORY_KEY = "trust.devicesPanel.memory";
/** Where truST 0.47 kept the computers of the workspace, which the project remembers since. */
const FORMER_COMPUTERS = "trust.devices.computers";

/** The panel's questions and the language server's commands that answer them. */
const COMMANDS = {
  view: "trust-lsp.devicesView",
  act: "trust-lsp.devicesAct",
  browse: "trust-lsp.devicesBrowse",
  search: "trust-lsp.devicesSearch",
  settings: "trust-lsp.devicesSettings",
  traffic: "trust-lsp.devicesTraffic",
  plant: "trust-lsp.devicesPlant",
} as const;

type Question = keyof typeof COMMANDS;
type Body = Record<string, unknown>;

/** What another part of the extension wants to see first. */
export interface Focus {
  readonly item?: string;
  readonly pane?: "add" | "issues" | "discover";
  readonly tab?: "overview" | "settings" | "activity";
  /** The equipment of an HMI page whose connections open beside the devices. */
  readonly equipment?: EquipmentFocus;
}

let open: DevicesPanel | undefined;

export function registerDevicesPanel(context: vscode.ExtensionContext): void {
  context.subscriptions.push(
    vscode.commands.registerCommand(DEVICES_PANEL_COMMAND, (focus?: Focus) => {
      open ??= new DevicesPanel(context, () => {
        open = undefined;
      });
      open.show(focus);
    }),
  );
}

/**
 * Puts the runtime at `endpoint`, which was installed on `computer`, on the canvas of `project`, or of the project that
 * the canvas shows. The canvas need not be open: the action needs only the settings.
 */
async function showInstalledRuntime(
  context: vscode.ExtensionContext,
  computer: string,
  endpoint: string,
  project?: string,
  more: object = {},
): Promise<void> {
  const op = { action: "computer.installed", payload: { computer, endpoint, ...more } };
  if (open?.shows(project)) {
    await open.perform(op);
    return;
  }
  const effects = new Effects(context, () => project, (at, installed, further) =>
    showInstalledRuntime(context, at, installed, project, further),
  );
  const reply = await execute(COMMANDS.act, {
    session: randomUUID(),
    op,
    values: {},
    project,
    host: await hostFacts(context, project),
    wait: true,
  });
  for (const effect of reply.effects ?? []) {
    await effects.run(effect);
  }
  if (reply.notice?.text) {
    void vscode.window.showWarningMessage(reply.notice.text);
  }
}

class DevicesPanel {
  private readonly session = randomUUID();
  private readonly effects: Effects;
  private readonly panel: vscode.WebviewPanel;
  private readonly subscriptions: vscode.Disposable[];
  private seq = 0;
  private project: string | undefined;
  /** The folder of a package registry, which the user chose for the project's settings. */
  private registry: string | undefined;
  /** Whether the page listens; what is sent before that waits. */
  private listening = false;
  private readonly unsent: object[] = [];
  private readonly equipment = new EquipmentPane((message) => this.post(message));
  private readonly replies = new Replies((effect, values) => this.effects.run(effect, values));
  /** The questions that wait until the panel is visible again: a hidden panel asks no runtime. */
  private readonly hidden: (() => void)[] = [];

  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly closed: () => void,
  ) {
    this.effects = new Effects(context, () => this.project, (computer, endpoint, more) =>
      showInstalledRuntime(context, computer, endpoint, this.project, more),
    );
    this.panel = vscode.window.createWebviewPanel(
      VIEW_TYPE,
      "Devices & Connections",
      vscode.ViewColumn.Active,
      {
        enableScripts: true,
        retainContextWhenHidden: true,
        localResourceRoots: [vscode.Uri.joinPath(context.extensionUri, "media")],
      },
    );
    const refresh = () => this.post({ type: "refresh" });
    this.subscriptions = [
      this.panel.webview.onDidReceiveMessage((message: unknown) => void this.receive(message)),
      this.panel.onDidChangeViewState(() => {
        if (this.panel.visible) {
          this.hidden.splice(0).forEach((resume) => resume());
        }
      }),
      this.panel.onDidDispose(() => this.dispose()),
      controllerModel.onDidChange(refresh),
      runtimeLifecycleService.onDidChange(refresh),
      onDidChangeManagedRuntimes(refresh),
      onDidChangeSelectedRuntime(refresh),
      onDidChangeRuntimeLabels(refresh),
      onDidChangeTransitions(refresh),
      onDidChangeToolchainInstall(refresh),
      onDidChangeInstallations(refresh),
    ];
    this.panel.webview.html = pageHtml(this.panel.webview, context.extensionUri);
  }

  show(focus: Focus | undefined): void {
    this.panel.reveal(undefined);
    if (focus?.item !== undefined || focus?.pane !== undefined) {
      this.post({ type: "show", item: focus.item, pane: focus.pane, tab: focus.tab });
    }
    if (focus?.equipment !== undefined) {
      this.equipment.show(focus.equipment).catch((error: unknown) => {
        void vscode.window.showErrorMessage(error instanceof Error ? error.message : String(error));
      });
    }
  }

  shows(project: string | undefined): boolean {
    return project === undefined || project === this.project;
  }

  /** An action that the extension itself asks for, to its end; what it selects is shown, and what it says. */
  async perform(op: { action: string; payload: object }): Promise<void> {
    const reply = (await this.ask("act", { op, values: {}, wait: true })) as Reply & {
      readonly ok?: boolean;
      readonly trouble?: string;
    };
    if (reply.ok === false) {
      throw new Error(reply.trouble || reply.notice?.text);
    }
    this.post({ type: "refresh" });
    if (reply.notice !== undefined) {
      this.post({ type: "say", notice: reply.notice });
    }
    for (const effect of reply.effects ?? []) {
      if (effect.kind === "select") {
        this.post({ type: "show", item: effect.item });
      }
    }
  }

  private dispose(): void {
    this.subscriptions.forEach((subscription) => subscription.dispose());
    this.equipment.dispose();
    this.hidden.length = 0;
    this.closed();
    void vscode.commands.executeCommand(CLOSE_COMMAND, { session: this.session }).then(
      undefined,
      // The session ends by itself with the language server.
      () => undefined,
    );
  }

  private post(message: object): void {
    if (this.listening) {
      void this.panel.webview.postMessage(message);
    } else {
      this.unsent.push(message);
    }
  }

  private async receive(message: unknown): Promise<void> {
    const { type, id, command, body, memory, root } = message as {
      readonly type?: string;
      readonly id?: number;
      readonly command?: Question | "effect";
      readonly body?: Body;
      readonly memory?: object;
      readonly root?: string;
    };
    switch (type) {
      case "ready":
        this.listening = true;
        this.recall();
        this.unsent.splice(0).forEach((waiting) => this.post(waiting));
        return;
      case "remember":
        await this.remember(memory);
        return;
      case "project":
        this.setProject(root);
        return;
      case "equipment":
        await this.equipment.handle(message as object);
        return;
      case "ask":
        if (id !== undefined && command !== undefined) {
          this.post({ type: "answer", id, ...(await this.answer(command, body ?? {})) });
        }
        return;
      default:
        return;
    }
  }

  private async answer(command: Question | "effect", body: Body): Promise<object> {
    try {
      return {
        result:
          command === "effect"
            ? await this.effects.run(body as unknown as HostEffect)
            : await this.ask(command, body),
      };
    } catch (error) {
      return { error: error instanceof Error ? error.message : String(error) };
    }
  }

  /** Asks the language server, and carries out what its answer asks of VS Code. */
  private async ask(question: Question, body: Body): Promise<object> {
    if (question === "view") {
      await this.visible();
    } else if (question === "settings") {
      return this.settings(body);
    } else if (question === "traffic") {
      return this.traffic(body);
    }
    const reply = await execute(COMMANDS[question], await this.request(question, body));
    this.setProject(reply.view?.project?.root ?? this.project);
    return this.replies.carryOut(reply, (body.values as Body | undefined) ?? {});
  }

  /**
   * The settings of an item, or of the project when none is named. A package registry has a folder
   * of its own, which only VS Code's dialog names: the page never says where to write.
   */
  private async settings({ pick, ...body }: Body): Promise<object> {
    if (pick === "registry") {
      const [folder] =
        (await vscode.window.showOpenDialog({
          title: "Choose the folder of the package registry",
          openLabel: "Open its settings",
          canSelectFiles: false,
          canSelectFolders: true,
        })) ?? [];
      this.registry = folder?.fsPath ?? this.registry;
    }
    const reply = (await execute(COMMANDS.settings, {
      ...body,
      session: this.session,
      // A chip keeps its own settings, and tells them only to who has its token.
      ...(body.item === undefined
        ? { registry_root: this.registry }
        : { host: await hostFacts(this.context, this.project) }),
    })) as { readonly new_token?: { readonly endpoint: string; readonly id: string } };
    if (reply.new_token !== undefined) {
      const { endpoint, id } = reply.new_token;
      const changes = (body.changes ?? []) as readonly { readonly id: string; readonly secret?: string }[];
      const token = changes.filter((change) => change.id === id).pop()?.secret;
      if (token !== undefined) {
        await setControlAuthToken(endpoint, token);
      }
    }
    return reply;
  }

  /** The traffic of a connection; with `save`, a file of that name whose place the user chooses. */
  private async traffic({ save, ...body }: Body): Promise<object> {
    const request = await this.request("traffic", body);
    if (typeof save !== "string") {
      return execute(COMMANDS.traffic, request);
    }
    const folder = this.project ?? os.homedir();
    const file = await vscode.window.showSaveDialog({
      title: "Save the traffic",
      defaultUri: vscode.Uri.file(path.join(folder, save)),
      filters: { "Packet capture": ["pcapng"] },
    });
    return file === undefined ? {} : execute(COMMANDS.traffic, { ...request, file: file.fsPath });
  }

  private async request(question: Question, body: Body): Promise<object> {
    const base = {
      ...body,
      session: this.session,
      host: await hostFacts(this.context, this.project),
    };
    switch (question) {
      case "view":
        return {
          ...base,
          seq: ++this.seq,
          project: this.project,
          workspace_folders: (vscode.workspace.workspaceFolders ?? []).map(
            (folder) => folder.uri.fsPath,
          ),
        };
      case "act":
        return { ...base, project: this.project };
      case "browse":
      case "search":
      case "traffic":
      case "plant":
        return base;
      case "settings":
        return body;
    }
  }

  private visible(): Promise<void> {
    return this.panel.visible
      ? Promise.resolve()
      : new Promise((resume) => {
          this.hidden.push(resume);
        });
  }

  /** The project that the canvas shows; each has its own arrangement. */
  private setProject(root: string | undefined): void {
    if (root !== this.project) {
      this.project = root;
      this.registry = undefined;
      this.recall();
      this.takeOver().catch(() => {
        // The canvas says why the project's computers cannot be read; the next opening tries again.
      });
    }
  }

  /** The computers that an earlier release kept here move into the project, once. */
  private async takeOver(): Promise<void> {
    const computers = this.context.workspaceState.get<unknown[]>(FORMER_COMPUTERS);
    if (this.project && computers !== undefined) {
      await this.perform({ action: "computer.adopt", payload: { computers } });
      await this.context.workspaceState.update(FORMER_COMPUTERS, undefined);
    }
  }

  private memories(): Record<string, object> {
    return this.context.workspaceState.get<Record<string, object>>(MEMORY_KEY, {});
  }

  private recall(): void {
    if (this.project !== undefined) {
      this.post({ type: "memory", memory: this.memories()[this.project] ?? {} });
    }
  }

  private async remember(memory: object | undefined): Promise<void> {
    if (this.project !== undefined && memory !== undefined) {
      await this.context.workspaceState.update(MEMORY_KEY, {
        ...this.memories(),
        [this.project]: memory,
      });
    }
  }
}

/** One command of the language server, whose absence is said in words that help. */
async function execute(command: string, argument: object): Promise<Reply> {
  try {
    return (await vscode.commands.executeCommand<Reply | undefined>(command, argument)) ?? {};
  } catch (error) {
    if (!(await vscode.commands.getCommands(true)).includes(command)) {
      throw new Error("The truST language server is not running yet.");
    }
    throw error;
  }
}
