// Install, update and remove truST on a Linux computer over SSH, and install it on a chip on USB (specification 25
// §5.2; specification 34, TARGET-04 and TARGET-11). `trust-runtime` does the work and talks in JSON lines: each step is
// a line on its standard output, a question is a line that the command waits on its standard input for an answer to, and
// the last line is the result. This module is VS Code's side of that talk. It runs the command, shows the words of its
// lines and passes the user's answers on. Every rule is the command's, so nothing here checks an address, a user name
// or a runtime name.

import { spawn } from "child_process";
import * as readline from "readline";
import * as vscode from "vscode";

import { getBinaryPath } from "./binary";
import { setControlAuthToken } from "./runtimeAuth";

const DEVICES_COMMAND = "trust-lsp.networkCanvas.open";
const COMPUTER_INSTALL_COMMAND = "trust-lsp.computer.install";
const COMPUTER_UPDATE_COMMAND = "trust-lsp.computer.update";
const COMPUTER_REMOVE_COMMAND = "trust-lsp.computer.remove";

type Operation = "update" | "remove";

/** The user name that signed in last, which the next command proposes. */
const LAST_USER_KEY = "trust.computer.lastUser";

/** What the progress notification says before the computer's name. */
const PROGRESS_TITLES: Record<Operation, string> = {
  update: "Updating truST on",
  remove: "Removing truST from",
};

const ADDRESS_PROMPT = "The computer's address, with :<port> when SSH listens on another port than 22";
const REMOVE = "Remove truST";
const REMOVE_AND_PROJECTS = "Remove truST and its projects";
const UPDATE = "Update truST";
const UPDATE_DETAIL =
  "Every program that runs there stops. Download each one again afterwards: a program of the older truST does not start on the new one. RETAIN variables keep their values.";
const REMOVE_DETAIL =
  "Its runtimes stop and their services are removed. Their projects and retained values stay unless you choose Remove truST and its projects.";
const TRUST_AND_SIGN_IN = "Trust and sign in";

/** The results that end an operation, in the command's last line. */
const RESULTS: ReadonlySet<string> = new Set(["installed", "updated", "removed", "failed"]);

/** How an operation ended: with the command's result line, or without one and with the words to show instead. */
type Ended =
  | { readonly kind: "result"; readonly line: Record<string, unknown> }
  | { readonly kind: "failure"; readonly message: string };

/**
 * Puts the runtime at an endpoint on the canvas, on the computer that it was installed on, under the name that the user
 * gave it. A chip is its own computer, and has what the user should know of the installation.
 */
export type Joined = (
  computer: string,
  endpoint: string,
  more: { readonly label?: string; readonly note?: string }
) => Promise<void>;

/** What to install on a chip, as the engine asked for it. */
export interface ChipInstall {
  readonly chip: string;
  readonly port?: string;
  readonly name?: string;
  readonly wifi?: string;
  readonly folder?: string;
  readonly reset?: boolean;
}

/** An installation that the canvas began: what it does now, or why it failed. */
export interface Installation {
  /** The computer's address, or what the canvas calls the chip. */
  readonly computer: string;
  readonly chip?: ChipInstall;
  readonly step: string;
  readonly failure?: string;
}

const installs = new Map<string, Installation>();
const installsChanged = new vscode.EventEmitter<void>();
export const onDidChangeInstallations = installsChanged.event;

/** The installations that run, and the last failed one of each computer. */
export function installations(): readonly Installation[] {
  return [...installs.values()];
}

/** The user name that signed in last to a computer. */
export function lastSshUser(context: vscode.ExtensionContext): string | undefined {
  return context.globalState.get<string>(LAST_USER_KEY);
}

/**
 * Installs truST on a computer of the canvas (specification 25 §5.2). The computer's card shows how far it is and, in
 * the end, why it failed; a runtime that was installed joins the canvas by `joined`. Not cancellable: a stopped
 * installation would leave the computer half changed.
 */
export async function installOnComputer(
  context: vscode.ExtensionContext,
  { computer, ssh, name }: { computer: string; ssh: string; name: string },
  joined: Joined
): Promise<void> {
  const show = (step: string, failure?: string): void => {
    installs.set(computer, { computer, step, failure });
    installsChanged.fire();
  };
  show("");
  try {
    await context.globalState.update(LAST_USER_KEY, ssh.slice(0, ssh.lastIndexOf("@")));
    const binary = getBinaryPath(context, "trust-runtime", "runtime.cli.path");
    const ended = await runOperation(
      binary,
      ["computer", "install", "--ssh", ssh, "--name", name, "--json"],
      show
    );
    if (ended.kind === "result" && ended.line.result === "installed") {
      await joined(computer, await keepToken(ended.line), { label: name });
      installs.delete(computer);
      installsChanged.fire();
    } else {
      show("", ended.kind === "failure" ? ended.message : words(ended.line.error));
    }
  } catch (error) {
    show("", error instanceof Error ? error.message : String(error));
  }
}

/** Takes an installation that failed off the canvas. */
export function forgetInstallation(computer: string): void {
  installs.delete(computer);
  installsChanged.fire();
}

/**
 * Installs truST on a chip on this computer's USB (specification 34 TARGET-04). `password` is the one of its Wi-Fi
 * network, which the user typed in the canvas's form. The chip has a frame of its own on the canvas until its runtime
 * stands there.
 */
export async function installOnChip(
  context: vscode.ExtensionContext,
  { computer, chip }: { computer: string; chip: ChipInstall },
  password: string,
  joined: Joined
): Promise<void> {
  const show = (step: string, failure?: string): void => {
    installs.set(computer, { computer, chip, step, failure });
    installsChanged.fire();
  };
  show("");
  const given = (option: string, value: string | undefined): string[] => (value === undefined ? [] : [option, value]);
  try {
    const ended = await runOperation(
      getBinaryPath(context, "trust-runtime", "runtime.cli.path"),
      [
        "firmware",
        "install",
        "--json",
        ...given("--chip", chip.chip),
        ...given("--port", chip.port),
        ...given("--name", chip.name),
        ...given("--wifi", chip.wifi),
        ...(chip.reset === true ? ["--reset-settings"] : []),
        ...(chip.folder === undefined ? [] : ["--", chip.folder]),
      ],
      show,
      password
    );
    if (ended.kind === "result" && ended.line.result === "installed") {
      const { line } = ended;
      // The cable asks for the same token as the network.
      await keepToken({ endpoint: line.usb, token: line.token });
      const endpoint = await keepToken(line);
      await joined("", endpoint, { label: chip.name, note: words(line.note) });
      forgetInstallation(computer);
    } else {
      show("", ended.kind === "failure" ? ended.message : words(ended.line.error));
    }
  } catch (error) {
    show("", error instanceof Error ? error.message : String(error));
  }
}

/** Installing starts on the canvas, which asks for the computer and shows how far it is. */
export function registerComputerInstall(context: vscode.ExtensionContext): void {
  context.subscriptions.push(
    vscode.commands.registerCommand(COMPUTER_INSTALL_COMMAND, () =>
      vscode.commands.executeCommand(DEVICES_COMMAND, { pane: "add" })
    ),
    vscode.commands.registerCommand(COMPUTER_UPDATE_COMMAND, (argument?: unknown) =>
      runComputerCommand(context, "update", argument)
    ),
    vscode.commands.registerCommand(COMPUTER_REMOVE_COMMAND, (argument?: unknown) =>
      runComputerCommand(context, "remove", argument)
    )
  );
}

/**
 * Asks for the computer (unless the command was given it) and the user, runs the operation under a progress
 * notification and shows how it ended. Dismissing any question ends the command before the operation starts.
 */
async function runComputerCommand(
  context: vscode.ExtensionContext,
  operation: Operation,
  argument: unknown
): Promise<void> {
  const binary = getBinaryPath(context, "trust-runtime", "runtime.cli.path");
  const given = givenComputer(argument);
  const computer = given ?? (await vscode.window.showInputBox({ prompt: ADDRESS_PROMPT }))?.trim();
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
  // The canvas, which names the computer, asked already.
  if (operation === "update" && given === undefined) {
    const choice = await vscode.window.showWarningMessage(
      `Update truST on ${computer}?`,
      { modal: true, detail: UPDATE_DETAIL },
      UPDATE
    );
    if (choice === undefined) {
      return;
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
  if (ended.kind === "failure") {
    void vscode.window.showErrorMessage(ended.message);
  } else if (ended.line.result === "failed") {
    void vscode.window.showErrorMessage(words(ended.line.error));
  } else {
    void vscode.window.showInformationMessage(words(ended.line.text));
  }
}

/** The computer that a command was given, `{ ssh }` as the `params` of a computer find hold it. */
function givenComputer(argument: unknown): string | undefined {
  const ssh =
    typeof argument === "object" && argument !== null ? (argument as { ssh?: unknown }).ssh : undefined;
  return typeof ssh === "string" && ssh !== "" ? ssh : undefined;
}

/**
 * Runs `trust-runtime` with `args` and plays the talk of its JSON lines: a started step's text and the share of a
 * step that is done go to `report`, and the questions are asked and answered; a `password` that the user typed already
 * answers its question. Answers when the process has ended and every line is handled; a line that is not a JSON object is ignored.
 */
function runOperation(
  binary: string,
  args: readonly string[],
  report: (message: string) => void,
  typed?: string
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
        const password =
          typed ??
          (await vscode.window.showInputBox({
            password: true,
            prompt: words(line.text),
            ignoreFocusOut: true,
          }));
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

/** Stores the token of the runtime that was installed, which is shown only once, and gives the runtime's endpoint. */
async function keepToken(line: Record<string, unknown>): Promise<string> {
  const endpoint = words(line.endpoint);
  const token = words(line.token);
  if (endpoint !== "" && token !== "") {
    await setControlAuthToken(endpoint, token);
  }
  return endpoint;
}

/** A text of the command's lines, which each carries the words that a person reads. */
function words(value: unknown): string {
  return typeof value === "string" ? value : "";
}

/** A line of a command's output as an object; a line that is not a JSON object is none. */
function parseJsonObject(text: string): Record<string, unknown> | undefined {
  try {
    const value: unknown = JSON.parse(text);
    return typeof value === "object" && value !== null && !Array.isArray(value)
      ? (value as Record<string, unknown>)
      : undefined;
  } catch {
    return undefined;
  }
}
