// Running values in the editor without a debug session (specification 14 §7.1.3). While the window is connected to
// the runtime that the runtime settings name online and no debug session runs, the active Structured Text editor shows
// after each variable of its visible lines the value that the running program holds, as CODESYS and TwinCAT monitor a
// source after Login. The language server chooses the variables, reads them over the window's connection and writes
// each text (`trust-lsp.runTargets`, action `runningValues`); this module asks at Live Values' pace, one request at a
// time, and draws the answers.

import * as vscode from "vscode";

import { affectsTrustConfiguration } from "./configuration";
import { controllerModel } from "./controllerBar";
import { ConnectionReader, type ConnectionTarget } from "./io-panel/connectionValues";
import { projectRequest, type ProjectAnswer } from "./projectRequest";
import { runtimeLifecycleService } from "./runtimeLifecycle";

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
export type RunningValuesStatus = ConnectionTarget & { readonly inlineValuesEnabled?: boolean };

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

  /** Follows `status` on `editor`: reads while the window is connected, the editor shows a source and no debug session runs. */
  follow(status: RunningValuesStatus | undefined, editor: vscode.TextEditor | undefined, debugging: boolean): void {
    const source = editor?.document.languageId === LANGUAGE ? editor : undefined;
    if (source !== this.editor) {
      this.clear();
    }
    this.editor = source;
    this.reader.follow(status, source !== undefined && !debugging && status?.inlineValuesEnabled !== false);
    if (!this.reader.target()) {
      this.clear();
    }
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

  private async read(status: ConnectionTarget): Promise<Read | undefined> {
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
    });
    return { editor, version, answer: answer.ok ? answer : { connected: true } };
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

/** Shows running values in the editor while the window is connected and no debug session runs (§7.1.3). */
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
  const follow = async (): Promise<void> => {
    const status = (await runtimeLifecycleService.snapshot().catch(() => undefined))?.status;
    running.follow(status, vscode.window.activeTextEditor, vscode.debug.activeDebugSession?.type === DEBUG_TYPE);
  };
  // Connect and Disconnect change the window's connection, which the values are read over.
  let connectionKey = "";
  context.subscriptions.push(
    decoration,
    { dispose: () => running.stop() },
    runtimeLifecycleService.onDidChange(() => void follow()),
    controllerModel.onDidChange(() => {
      const view = controllerModel.current();
      const key = JSON.stringify([view?.target.endpoint ?? null, view?.bar?.session?.id ?? null]);
      if (key !== connectionKey) {
        connectionKey = key;
        void follow();
      }
    }),
    vscode.window.onDidChangeActiveTextEditor(() => void follow()),
    vscode.debug.onDidStartDebugSession(() => void follow()),
    vscode.debug.onDidTerminateDebugSession(() => void follow()),
    vscode.workspace.onDidChangeConfiguration((event) => {
      if (affectsTrustConfiguration(event, "runtime.inlineValuesEnabled")) {
        void follow();
      }
    }),
    vscode.workspace.onDidChangeTextDocument((event) => running.changed(event.document))
  );
  void follow();
}
