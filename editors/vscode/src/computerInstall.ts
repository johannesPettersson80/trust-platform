// Install, update and remove truST on a Linux computer over SSH (specification 25 §5.2, "Install over SSH";
// specification 34, TARGET-11). `trust-runtime computer install|update|remove --json` does the work and talks in JSON
// lines: each step is a line on its standard output, a question is a line that the command waits on its standard input
// for an answer to, and the last line is the result. This module is VS Code's side of that talk. It runs the command,
// shows the words of its lines in VS Code's own dialogs and passes the user's answers on. Every rule is the command's,
// so nothing here checks an address, a user name or a runtime name.

import { spawn } from "child_process";
import * as readline from "readline";
import * as vscode from "vscode";

import { getBinaryPath } from "./binary";
import { parseJsonObject, pickComputer } from "./computerSearch";
import { presentCanvasReply } from "./networkCanvas/canvasCommands";
import { joinFleet } from "./networkCanvas/fleetActions";
import { setControlAuthToken } from "./runtimeAuth";

export const COMPUTER_INSTALL_COMMAND = "trust-lsp.computer.install";
const COMPUTER_UPDATE_COMMAND = "trust-lsp.computer.update";
const COMPUTER_REMOVE_COMMAND = "trust-lsp.computer.remove";

type Operation = "install" | "update" | "remove";

/** The user name that signed in last, which the next command proposes. */
const LAST_USER_KEY = "trust.computer.lastUser";

/** What the progress notification says before the computer's name. */
const PROGRESS_TITLES: Record<Operation, string> = {
  install: "Installing truST on",
  update: "Updating truST on",
  remove: "Removing truST from",
};

const RUNTIME_NAME_PROMPT = "The runtime's name; leave it empty for the default";
const REMOVE = "Remove truST";
const REMOVE_AND_PROJECTS = "Remove truST and its projects";
const REMOVE_DETAIL =
  "Its runtimes stop and their services are removed. Their projects and retained values stay unless you choose Remove truST and its projects.";
const TRUST_AND_SIGN_IN = "Trust and sign in";
const SHOW_IN_DEVICES = "Show in Devices & Connections";

/** The results that end an operation, in the command's last line. */
const RESULTS: ReadonlySet<string> = new Set(["installed", "updated", "removed", "failed"]);

/** How an operation ended: with the command's result line, or without one and with the words to show instead. */
type Ended =
  | { readonly kind: "result"; readonly line: Record<string, unknown> }
  | { readonly kind: "failure"; readonly message: string };

export function registerComputerInstall(context: vscode.ExtensionContext): void {
  const commands: ReadonlyArray<readonly [string, Operation]> = [
    [COMPUTER_INSTALL_COMMAND, "install"],
    [COMPUTER_UPDATE_COMMAND, "update"],
    [COMPUTER_REMOVE_COMMAND, "remove"],
  ];
  for (const [command, operation] of commands) {
    context.subscriptions.push(
      vscode.commands.registerCommand(command, (argument?: unknown) =>
        runComputerCommand(context, operation, argument)
      )
    );
  }
}

/**
 * Asks for the computer (unless the command was given it), the user and, for an install, the runtime's name, runs the
 * operation under a progress notification and shows how it ended. Dismissing any question ends the command before
 * the operation starts.
 */
export async function runComputerCommand(
  context: vscode.ExtensionContext,
  operation: Operation,
  argument: unknown,
  onInstalled?: (endpoint: string) => Promise<void>
): Promise<void> {
  const binary = getBinaryPath(context, "trust-runtime", "runtime.cli.path");
  const computer = givenComputer(argument) ?? (await pickComputer(binary))?.ssh;
  if (computer === undefined) {
    return;
  }
  const typedUser = await vscode.window.showInputBox({
    value: context.globalState.get<string>(LAST_USER_KEY),
    prompt: `The user who signs in on ${computer}`,
  });
  if (typedUser === undefined) {
    return;
  }
  const user = typedUser.trim();
  const args = ["computer", operation, "--ssh", `${user}@${computer}`];
  if (operation === "install") {
    const typedName = await vscode.window.showInputBox({ prompt: RUNTIME_NAME_PROMPT });
    if (typedName === undefined) {
      return;
    }
    const name = typedName.trim();
    if (name !== "") {
      args.push("--name", name);
    }
  }
  if (operation === "remove") {
    const choice = await vscode.window.showWarningMessage(
      `Remove truST from ${computer}?`,
      { modal: true, detail: REMOVE_DETAIL },
      REMOVE,
      REMOVE_AND_PROJECTS
    );
    if (choice === undefined) {
      return;
    }
    if (choice === REMOVE_AND_PROJECTS) {
      args.push("--delete-projects");
    }
  }
  args.push("--json");
  await context.globalState.update(LAST_USER_KEY, user);

  // Not cancellable: a stopped operation would leave the computer half changed (specification 25 §5.2).
  const ended = await vscode.window.withProgress(
    {
      location: vscode.ProgressLocation.Notification,
      title: `${PROGRESS_TITLES[operation]} ${computer}`,
      cancellable: false,
    },
    (progress) => runOperation(binary, args, (message) => progress.report({ message }))
  );
  await presentEnd(ended, onInstalled);
}

/** The computer that a command was given, `{ ssh }` as the `params` of a computer find hold it. */
function givenComputer(argument: unknown): string | undefined {
  const ssh =
    typeof argument === "object" && argument !== null ? (argument as { ssh?: unknown }).ssh : undefined;
  return typeof ssh === "string" && ssh !== "" ? ssh : undefined;
}

/**
 * Runs `trust-runtime` with `args` and plays the talk of its JSON lines: a started step's text and the share of a
 * `package` or `send` step that is done go to `report`, and the questions are asked and answered. Answers when the
 * process has ended and every line is handled; a line that is not a JSON object is ignored.
 */
function runOperation(
  binary: string,
  args: readonly string[],
  report: (message: string) => void
): Promise<Ended> {
  return new Promise((resolve) => {
    const child = spawn(binary, args, { windowsHide: true });
    let stderr = "";
    let spawnError: Error | undefined;
    let status: string | undefined;
    let result: Record<string, unknown> | undefined;
    let stepText = "";
    // A question waits for its answer before the next line is handled.
    let handled: Promise<void> = Promise.resolve();

    const answer = (value: unknown): void => {
      child.stdin.write(`${JSON.stringify(value)}\n`);
    };
    const handle = async (line: Record<string, unknown>): Promise<void> => {
      if (line.state === "started" && typeof line.text === "string") {
        stepText = line.text;
        report(stepText);
      } else if (typeof line.bytes === "number" && typeof line.total === "number" && line.total > 0) {
        report(`${stepText} (${Math.floor((100 * line.bytes) / line.total)} %)`);
      } else if (line.ask === "host_key") {
        const chosen = await vscode.window.showWarningMessage(
          words(line.text),
          { modal: true },
          TRUST_AND_SIGN_IN
        );
        answer({ host_key: chosen === TRUST_AND_SIGN_IN });
      } else if (line.ask === "password") {
        const password = await vscode.window.showInputBox({
          password: true,
          prompt: words(line.text),
          ignoreFocusOut: true,
        });
        answer({ password: password ?? null });
      } else if (typeof line.result === "string" && RESULTS.has(line.result)) {
        result = line;
      }
    };
    const end = (): void => {
      void handled.then(() => {
        if (result) {
          resolve({ kind: "result", line: result });
        } else {
          resolve({
            kind: "failure",
            message: spawnError?.message ?? (stderr.trim() || `trust-runtime ended with status ${status}`),
          });
        }
      });
    };

    // A write after the process ended fails here; the end of the process is reported below.
    child.stdin.on("error", () => undefined);
    child.stderr.setEncoding("utf8");
    child.stderr.on("data", (chunk: string) => {
      stderr += chunk;
    });
    readline.createInterface({ input: child.stdout }).on("line", (text) => {
      const line = parseJsonObject(text);
      if (line) {
        handled = handled.then(() => handle(line));
      }
    });
    child.on("error", (error) => {
      spawnError = error;
      end();
    });
    child.on("close", (code, signal) => {
      status = String(code ?? signal);
      end();
    });
  });
}

/** Shows how the operation ended, in the words of the command. */
async function presentEnd(ended: Ended, onInstalled?: (endpoint: string) => Promise<void>): Promise<void> {
  if (ended.kind === "failure") {
    void vscode.window.showErrorMessage(ended.message);
    return;
  }
  const { line } = ended;
  if (line.result === "installed") {
    await presentInstalled(line, onInstalled);
  } else if (line.result === "failed") {
    void vscode.window.showErrorMessage(words(line.error));
  } else {
    void vscode.window.showInformationMessage(words(line.text));
  }
}

/**
 * An install's end: the token is stored for the runtime's endpoint, which joins the fleet by `add_host`'s rule, and the
 * result's text offers Devices & Connections.
 */
async function presentInstalled(line: Record<string, unknown>, onInstalled?: (endpoint: string) => Promise<void>): Promise<void> {
  const endpoint = words(line.endpoint);
  const token = words(line.token);
  if (endpoint !== "") {
    // The token is shown only once, so it is stored before the fleet step, which can fail.
    if (token !== "") {
      await setControlAuthToken(endpoint, token);
    }
    try {
      await onInstalled?.(endpoint);
      void presentCanvasReply(await joinFleet(endpoint, true));
    } catch (error) {
      const reason = error instanceof Error ? error.message : String(error);
      void vscode.window.showWarningMessage(`${endpoint} could not be added to the fleet: ${reason}`);
    }
  }
  const chosen = await vscode.window.showInformationMessage(words(line.text), SHOW_IN_DEVICES);
  if (chosen === SHOW_IN_DEVICES) {
    await vscode.commands.executeCommand("trust-lsp.networkCanvas.open");
  }
}

/** A text of the command's lines, which each carries the words that a person reads. */
function words(value: unknown): string {
  return typeof value === "string" ? value : "";
}
