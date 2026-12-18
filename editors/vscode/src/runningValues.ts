// Running values (specification 14 §7.1.3). Follow the visible ST editor and forward the selected
// controller and session facts to Rust. The paused frame has its own inline provider.

import * as vscode from "vscode";

import { affectsTrustConfiguration, getTrustConfiguration } from "./configuration";
import { controllerModel, type ControllerTarget } from "./controllerBar";
import { ConnectionReader, type ConnectionTarget, sameTarget } from "./io-panel/connectionValues";
import { projectRequest, type ProjectAnswer } from "./projectRequest";
import { runtimeLifecycleService } from "./runtimeLifecycle";
import { getSelectedRuntimeId, onDidChangeSelectedRuntime } from "./selectedRuntime";

const LANGUAGE = "structured-text";
const DEBUG_TYPE = "structured-text";

type Position = { readonly line: number; readonly character: number };

/** A value that the language server answered: where its variable stands, and the text drawn after it. */
export type RunningValue = {
  readonly range: { readonly start: Position; readonly end: Position };
  readonly text: string;
};

/** The language server's answer to `runningValues`. */
export type RunningValuesAnswer =
  | { readonly connected: false }
  | { readonly connected: true; readonly values?: readonly RunningValue[]; readonly failure?: unknown };

/** The runtime status that the values follow: the target, and whether inline values are shown at all. */
export type RunningValuesStatus = ConnectionTarget & {
  readonly inlineValuesEnabled?: boolean;
  readonly controller?: Pick<ControllerTarget, "owner" | "endpoint" | "process" | "authToken"> & {
    readonly expected: unknown;
    readonly simulatorSessionId?: string;
    readonly session?: {
      readonly id: string;
      readonly request: string;
      readonly endpoint?: string;
      readonly controlEndpoint?: string;
    };
  };
};

/** Sends `runningValues` to the language server. */
export type RunningValuesRequest = (argument: object) => Promise<ProjectAnswer<RunningValuesAnswer>>;

/** Draws `values` on `editor`, replacing what it drew there before; none clears it. */
export type DrawValues = (editor: vscode.TextEditor, values: vscode.DecorationOptions[]) => void;

/** An answer, with the editor and the version of its document that it was asked for. */
type Read = { readonly editor: vscode.TextEditor; readonly version: number; readonly answer: RunningValuesAnswer };

/** Reads and draws the running values of the active Structured Text editor while the window is connected. */
export class RunningValues {
  private readonly reader: ConnectionReader<Read | undefined>;
  private editor: vscode.TextEditor | undefined;
  private current: RunningValuesStatus | undefined;
  private drawnOn: vscode.TextEditor | undefined;

  constructor(
    private readonly request: RunningValuesRequest,
    private readonly draw: DrawValues,
    interval?: number
  ) {
    this.reader = new ConnectionReader<Read | undefined>(
      (status) => this.read(status),
      (read) => this.show(read),
      interval
    );
  }

  /** Forward only the frame and session belonging to this controller, even if a different
   * debug session has keyboard focus or stopped at a breakpoint. */
  followController(
    status: RunningValuesStatus | undefined,
    paused: ReadonlySet<string>,
    lifecycle: Pick<typeof runtimeLifecycleService, "getSimulatorSession" | "getAttachedSession"> = runtimeLifecycleService
  ): void {
    const controller = status?.controller;
    const session = controller?.owner === "simulator"
      ? lifecycle.getSimulatorSession()
      : lifecycle.getAttachedSession(controller?.endpoint);
    if (status && controller && session) {
      const { request, endpoint, controlEndpoint } = session.configuration;
      status = {
        ...status,
        controller: { ...controller, session: { id: session.id, request, endpoint, controlEndpoint } },
      };
    }
    this.followVisible(status, vscode.window.activeTextEditor, vscode.window.visibleTextEditors, !!session && paused.has(session.id));
  }

  /** A webview can take keyboard focus from a still visible source. Never pick an arbitrary other source. */
  followVisible(
    status: RunningValuesStatus | undefined,
    active: vscode.TextEditor | undefined,
    visible: readonly vscode.TextEditor[],
    paused: boolean
  ): void {
    const last = this.editor;
    this.follow(status, active ?? (last && visible.includes(last) ? last : undefined), paused);
  }

  /** Invalidate an old read even if the same editor or target becomes visible again before it answers. */
  follow(status: RunningValuesStatus | undefined, editor: vscode.TextEditor | undefined, paused: boolean): void {
    const source = editor?.document.languageId === LANGUAGE ? editor : undefined;
    const previous = this.current;
    const old = previous?.controller;
    const next = status?.controller;
    if (
      source !== this.editor ||
      (previous && status && !sameTarget(previous, status)) ||
      old?.session?.id !== next?.session?.id ||
      old?.simulatorSessionId !== next?.simulatorSessionId ||
      old?.owner !== next?.owner ||
      old?.process !== next?.process ||
      old?.authToken !== next?.authToken ||
      JSON.stringify(old?.expected) !== JSON.stringify(next?.expected)
    ) {
      this.stop();
    }
    this.editor = source;
    this.current = status;
    const visible = source !== undefined && !paused && status?.inlineValuesEnabled !== false;
    if (next) {
      this.reader.observe(visible ? status : undefined);
    } else {
      this.reader.follow(status, visible);
    }
    if (!this.reader.target()) {
      this.clear();
    }
  }

  /** Drop reads from before a selection notification. Recheck the current view immediately:
   * persisting the same selection need not change the controller model or fire another event. */
  watchSelection(changed: vscode.Event<void>, follow: () => void): vscode.Disposable {
    return changed(() => {
      this.stop();
      follow();
    });
  }

  /** Clears the values drawn on `document` when it changes: they stand at the old places until the next read. */
  changed(document: vscode.TextDocument): void {
    if (this.drawnOn?.document === document) {
      this.clear();
    }
  }

  stop(): void {
    this.reader.stop();
    this.clear();
  }

  private async read(status: RunningValuesStatus): Promise<Read | undefined> {
    const editor = this.editor;
    const visible = editor?.visibleRanges ?? [];
    if (!editor || visible.length === 0) {
      return undefined;
    }
    const version = editor.document.version;
    const end = editor.document.lineAt(visible[visible.length - 1].end.line).range.end;
    const answer = await this.request({
      action: "runningValues",
      uri: editor.document.uri.toString(),
      range: { start: { line: visible[0].start.line, character: 0 }, end: { line: end.line, character: end.character } },
      runtimeMode: status.runtimeMode,
      endpoint: status.endpoint,
      projectEndpoint: status.projectEndpoint ?? "",
      ...(status.controller ? { controller: status.controller } : {}),
    }).catch(() => undefined);
    return { editor, version, answer: answer?.ok ? answer : { connected: true } };
  }

  /** Draws an answer on the editor it was asked for, unless that editor is no longer followed or its text changed. */
  private show(read: Read | undefined): void {
    if (!read || read.editor !== this.editor || read.editor.document.version !== read.version) {
      return;
    }
    const values = read.answer.connected ? (read.answer.values ?? []) : [];
    this.draw(
      read.editor,
      values.map((value) => ({
        range: new vscode.Range(
          value.range.start.line,
          value.range.start.character,
          value.range.end.line,
          value.range.end.character
        ),
        renderOptions: { after: { contentText: value.text } },
      }))
    );
    this.drawnOn = read.editor;
  }

  private clear(): void {
    if (this.drawnOn) {
      this.draw(this.drawnOn, []);
      this.drawnOn = undefined;
    }
  }
}

/** DAP changes which decorations own the editor. truST answers Continue with a response,
 * with no separate continued event (trust-debug, handlers/run_control.rs). */
export function frameTracker(showFrame: (paused: boolean) => void): vscode.DebugAdapterTracker {
  return {
    onDidSendMessage(message) {
      if (message?.type === "event" && message.event === "stopped") {
        showFrame(true);
      } else if (
        (message?.type === "event" && message.event === "continued") ||
        (message?.type === "response" && message.command === "continue" && message.success === true)
      ) {
        showFrame(false);
      }
    },
  };
}

/** Shows running values in the editor while the PLC runs (§7.1.3). */
export function registerRunningValues(context: vscode.ExtensionContext): void {
  const decoration = vscode.window.createTextEditorDecorationType({
    after: {
      color: new vscode.ThemeColor("editor.inlineValuesForeground"),
      backgroundColor: new vscode.ThemeColor("editor.inlineValuesBackground"),
    },
    rangeBehavior: vscode.DecorationRangeBehavior.ClosedClosed,
  });
  const running = new RunningValues(
    (argument) => projectRequest<RunningValuesAnswer>("trust-lsp.runTargets", argument),
    (editor, values) => editor.setDecorations(decoration, values)
  );
  const paused = new Set<string>();
  const follow = (): void => {
    const view = controllerModel.current();
    const target = view?.selectionId === getSelectedRuntimeId() ? view?.target : undefined;
    const config = getTrustConfiguration(target?.folder ? vscode.Uri.file(target.folder) : runtimeLifecycleService.runtimeConfigTarget());
    const status: RunningValuesStatus | undefined = target && view?.bar?.tone === "running" ? {
      runtimeMode: config.get<string>("runtime.mode", "simulate"),
      endpoint: target.endpoint ?? "",
      inlineValuesEnabled: config.get<boolean>("runtime.inlineValuesEnabled", true),
      controller: {
        owner: target.owner,
        endpoint: target.endpoint,
        process: target.process,
        authToken: target.owner === "managed" ? target.authToken : undefined,
        expected: view.expected,
        simulatorSessionId: view.targets.selected.controller?.simulatorSessionId,
      },
    } : undefined;
    running.followController(status, paused);
  };
  context.subscriptions.push(
    decoration,
    { dispose: () => running.stop() },
    controllerModel.onDidChange(follow),
    runtimeLifecycleService.onDidChange(follow),
    running.watchSelection(onDidChangeSelectedRuntime, follow),
    vscode.window.onDidChangeActiveTextEditor(follow),
    vscode.window.onDidChangeVisibleTextEditors(follow),
    vscode.debug.onDidStartDebugSession(follow),
    vscode.debug.onDidChangeActiveDebugSession(follow),
    vscode.debug.onDidTerminateDebugSession((session) => {
      paused.delete(session.id);
      follow();
    }),
    vscode.debug.registerDebugAdapterTrackerFactory(DEBUG_TYPE, {
      createDebugAdapterTracker: (session) =>
        frameTracker((held) => {
          if (held) paused.add(session.id);
          else paused.delete(session.id);
          follow();
        }),
    }),
    vscode.workspace.onDidChangeConfiguration((event) => {
      if (affectsTrustConfiguration(event, "runtime.inlineValuesEnabled")) follow();
    }),
    vscode.workspace.onDidChangeTextDocument((event) => running.changed(event.document))
  );
  follow();
}
