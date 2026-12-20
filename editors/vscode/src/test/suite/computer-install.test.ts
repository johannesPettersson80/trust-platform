// Specification 25 §5.2, "Install over SSH" (specification 34, TARGET-11): three commands run
// `trust-runtime computer install|update|remove --json` and show what its JSON lines say, in VS Code's own dialogs; the
// command decides everything. The command here is a stand-in script that answers as trust-runtime does (specification 34,
// "Command line"): it plays the scenario that a test wrote beside it, and logs how it was called and what it read from
// its standard input. The language server, the token store and the fleet setting are the extension's own.
import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";

import { getTrustConfiguration } from "../../configuration";
import { DEVICES_CANVAS_ACT_COMMAND } from "../../networkCanvas/canvasCommands";
import { DeviceSearch } from "../../networkCanvas/deviceSearch";
import { addComputer, installHostRuntime, workspaceComputers } from "../../networkCanvas/computers";
import { requestCanvasTopology } from "../../networkCanvas/canvasCommands";
import { decodeCanvasMessage } from "../../networkCanvas/canvasMessageRouter";
import { getControlAuthToken, setControlAuthToken } from "../../runtimeAuth";

/** The computer that the commands are given, and the control endpoint of the runtime that an install of it reports. */
const COMPUTER = "192.168.7.2:22";
const ENDPOINT = "tls://192.168.7.2:9901";
const OPEN_DEVICES_COMMAND = "trust-lsp.networkCanvas.open";
const ADDRESS_PROMPT = "The computer's address, with :<port> when SSH listens on another port than 22";
const RUNTIME_NAME_PROMPT = "The runtime's name; leave it empty for the default";
const REMOVE_DETAIL =
  "Its runtimes stop and their services are removed. Their projects and retained values stay unless you choose Remove truST and its projects.";
const HOST_KEY_TEXT =
  "The authenticity of 192.168.7.2 can't be established. Its SHA256 fingerprint is SHA256:abc123. Trust it and sign in?";
const SSH_IDENTIFICATION = "SSH-2.0-OpenSSH_9.2p1 Debian-2+deb12u3";

/**
 * The stand-in `trust-runtime`: it logs its arguments and every line it reads, then plays the scenario of the command it
 * was called with (the first argument): print a line, wait for a line on its standard input, or wait, and end with its
 * standard error and its exit status. A SIGTERM is logged, which is how a test sees that its search was stopped.
 */
const STAND_IN = String.raw`#!/usr/bin/env node
"use strict";
const fs = require("fs");
const path = require("path");
const readline = require("readline");

const command = process.argv[2];
const log = (entry) => fs.appendFileSync(path.join(__dirname, "log.jsonl"), JSON.stringify(entry) + "\n");
log({ argv: process.argv.slice(2) });

const scenarios = JSON.parse(fs.readFileSync(path.join(__dirname, "scenario.json"), "utf8"));
const scenario = scenarios[command] || {};

process.on("SIGTERM", () => {
  log({ signal: "SIGTERM", command });
  process.exit(143);
});

const waiting = [];
const lines = [];
let closed = false;
const input = readline.createInterface({ input: process.stdin });
input.on("line", (line) => {
  log({ stdin: line, command });
  const resume = waiting.shift();
  if (resume) resume(line);
  else lines.push(line);
});
input.on("close", () => {
  closed = true;
  waiting.splice(0).forEach((resume) => resume(null));
});
function read() {
  return new Promise((resolve) => {
    if (lines.length > 0) resolve(lines.shift());
    else if (closed) resolve(null);
    else waiting.push(resolve);
  });
}

(async () => {
  for (const action of scenario.actions || []) {
    if ("print" in action) {
      fs.writeSync(1, (typeof action.print === "string" ? action.print : JSON.stringify(action.print)) + "\n");
    } else if (action.read) {
      await read();
    } else if (action.wait) {
      await new Promise((resolve) => setTimeout(resolve, action.wait));
    }
  }
  if (scenario.stderr) fs.writeSync(2, scenario.stderr);
  process.exit(scenario.exit || 0);
})();
`;

/** One step of a scenario: print a line (a string as it is, anything else as JSON), wait for an answer line, or wait. */
type Action = { print: unknown } | { read: true } | { wait: number };

interface Run {
  readonly actions?: Action[];
  readonly stderr?: string;
  readonly exit?: number;
}

/** What the stand-in plays for `trust-runtime discover` and for `trust-runtime computer`. */
interface Scenario {
  readonly discover?: Run;
  readonly computer?: Run;
}

interface LogEntry {
  readonly argv?: string[];
  readonly stdin?: string;
  readonly signal?: string;
  readonly command?: string;
}

interface RecordedWarning {
  readonly message: string;
  readonly options: vscode.MessageOptions | undefined;
  readonly buttons: string[];
}

interface RecordedInfo {
  readonly message: string;
  readonly buttons: string[];
}

/** The dialogs that a command showed, in order. */
interface Dialogs {
  readonly boxes: vscode.InputBoxOptions[];
  readonly warnings: RecordedWarning[];
  readonly infos: RecordedInfo[];
  readonly errors: string[];
  restore(): void;
}

/** How the stubbed dialogs answer; an answer of undefined dismisses the dialog. */
interface Answers {
  readonly box?: (options: vscode.InputBoxOptions) => string | undefined;
  readonly warning?: (message: string, buttons: string[]) => string | undefined;
  readonly info?: (buttons: string[]) => string | undefined;
}

/** The quick pick that `vscode.window.createQuickPick` is replaced by: it records what the command does to it. */
class FakeQuickPick {
  readonly itemHistory: vscode.QuickPickItem[][] = [];
  readonly busyHistory: boolean[] = [];
  selectedItems: readonly vscode.QuickPickItem[] = [];
  disposed = false;
  private current: readonly vscode.QuickPickItem[] = [];
  private shown = false;
  private readonly accepted: Array<() => void> = [];
  private readonly hidden: Array<() => void> = [];

  get items(): readonly vscode.QuickPickItem[] {
    return this.current;
  }
  set items(value: readonly vscode.QuickPickItem[]) {
    this.current = value;
    this.itemHistory.push([...value]);
  }
  get busy(): boolean {
    return this.busyHistory[this.busyHistory.length - 1] ?? false;
  }
  set busy(value: boolean) {
    this.busyHistory.push(value);
  }
  onDidAccept(listener: () => void): vscode.Disposable {
    this.accepted.push(listener);
    return new vscode.Disposable(() => undefined);
  }
  onDidHide(listener: () => void): vscode.Disposable {
    this.hidden.push(listener);
    return new vscode.Disposable(() => undefined);
  }
  show(): void {
    this.shown = true;
  }
  hide(): void {
    if (this.shown) {
      this.shown = false;
      this.hidden.forEach((listener) => listener());
    }
  }
  dispose(): void {
    this.disposed = true;
    this.hide();
  }
  /** The user accepts `item`. */
  accept(item: vscode.QuickPickItem): void {
    this.selectedItems = [item];
    this.accepted.forEach((listener) => listener());
  }
}

/** Where the stand-in lives, set up for the suite. */
const fake = { folder: "", executable: "", scenario: "", log: "" };

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/** Polls `done` until it holds, and fails naming `what` when it does not within `timeoutMs`. */
async function waitUntil(
  what: string,
  done: () => boolean | Promise<boolean>,
  timeoutMs = 10000
): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (!(await done())) {
    if (Date.now() > deadline) {
      assert.fail(`Timed out waiting for ${what}.`);
    }
    await delay(50);
  }
}

/** Waits until a command has opened its quick pick, and answers it. */
async function openedPick(picks: readonly FakeQuickPick[]): Promise<FakeQuickPick> {
  await waitUntil("the pick", () => picks.length > 0);
  return picks[0];
}

/** Waits until the language client has registered the server's canvas command, which an install's fleet step asks. */
async function languageServerReady(): Promise<void> {
  await waitUntil(
    "the language server's canvas command",
    async () => (await vscode.commands.getCommands(true)).includes(DEVICES_CANVAS_ACT_COMMAND),
    30000
  );
}

/** Writes what the stand-in plays from now on, and clears its log. */
function playScenario(scenario: Scenario): void {
  const next = `${fake.scenario}.next`;
  fs.writeFileSync(next, JSON.stringify(scenario));
  fs.renameSync(next, fake.scenario);
  fs.writeFileSync(fake.log, "");
}

function logEntries(): LogEntry[] {
  return fs
    .readFileSync(fake.log, "utf8")
    .split("\n")
    .filter((line) => line !== "")
    .map((line) => JSON.parse(line) as LogEntry);
}

/** The argument lists of the stand-in's runs of `command`: `discover` or `computer`. */
function runsOf(command: string): string[][] {
  const runs: string[][] = [];
  for (const entry of logEntries()) {
    if (entry.argv && entry.argv[0] === command) {
      runs.push(entry.argv);
    }
  }
  return runs;
}

/** The lines that the stand-in read from its standard input while it ran `command`. */
function answersTo(command: string): string[] {
  const lines: string[] = [];
  for (const entry of logEntries()) {
    if (entry.command === command && entry.stdin !== undefined) {
      lines.push(entry.stdin);
    }
  }
  return lines;
}

/** A `device` line of `trust-runtime discover --json` for a computer. */
function computerDevice(
  id: string,
  identity: Record<string, string>,
  ssh: string
): Record<string, unknown> {
  return {
    event: "device",
    id,
    addresses: [identity.address],
    finds: [
      {
        protocol: "computer",
        source: "usb_network",
        confidence: "confirmed",
        simulated: false,
        identity: { kind: "computer", ...identity },
        params: { ssh },
      },
    ],
  };
}

function stubDialogs(answers: Answers): Dialogs {
  const windowLike = vscode.window as unknown as Record<string, unknown>;
  const names = ["showInputBox", "showWarningMessage", "showInformationMessage", "showErrorMessage"] as const;
  const originals = names.map((name) => [name, windowLike[name]] as const);
  const dialogs: Dialogs = {
    boxes: [],
    warnings: [],
    infos: [],
    errors: [],
    restore: () => {
      for (const [name, original] of originals) {
        windowLike[name] = original;
      }
    },
  };
  windowLike.showInputBox = async (options: vscode.InputBoxOptions = {}) => {
    dialogs.boxes.push(options);
    return answers.box?.(options);
  };
  windowLike.showWarningMessage = async (message: string, ...rest: unknown[]) => {
    const buttons = rest.filter((item): item is string => typeof item === "string");
    const options = rest.find((item): item is vscode.MessageOptions => typeof item === "object" && item !== null);
    dialogs.warnings.push({ message, options, buttons });
    return answers.warning?.(message, buttons);
  };
  windowLike.showInformationMessage = async (message: string, ...buttons: string[]) => {
    dialogs.infos.push({ message, buttons });
    return answers.info?.(buttons);
  };
  windowLike.showErrorMessage = async (message: string) => {
    dialogs.errors.push(message);
    return undefined;
  };
  return dialogs;
}

/** Runs `run` with the dialogs stubbed, and puts the real ones back afterwards. */
async function withDialogs<T>(answers: Answers, run: (dialogs: Dialogs) => Promise<T>): Promise<T> {
  const dialogs = stubDialogs(answers);
  try {
    return await run(dialogs);
  } finally {
    dialogs.restore();
  }
}

function stubQuickPick(): { readonly picks: FakeQuickPick[]; restore(): void } {
  const windowLike = vscode.window as unknown as Record<string, unknown>;
  const original = windowLike.createQuickPick;
  const picks: FakeQuickPick[] = [];
  windowLike.createQuickPick = () => {
    const pick = new FakeQuickPick();
    picks.push(pick);
    return pick;
  };
  return {
    picks,
    restore: () => {
      windowLike.createQuickPick = original;
    },
  };
}

type ProgressTask = (
  progress: vscode.Progress<{ message?: string; increment?: number }>,
  token: vscode.CancellationToken
) => Thenable<unknown>;

interface RecordedProgress {
  options?: vscode.ProgressOptions;
  readonly reports: string[];
  restore(): void;
}

/**
 * Records the progress notification titled `title`: its options and the messages it reports. Every other progress
 * notification, the language client's among them, is shown as it is.
 */
function stubProgress(title: string): RecordedProgress {
  const windowLike = vscode.window as unknown as Record<string, unknown>;
  const original = windowLike.withProgress as (
    options: vscode.ProgressOptions,
    task: ProgressTask
  ) => Thenable<unknown>;
  const recorded: RecordedProgress = {
    reports: [],
    restore: () => {
      windowLike.withProgress = original;
    },
  };
  windowLike.withProgress = (options: vscode.ProgressOptions, task: ProgressTask) => {
    if (options.title !== title) {
      return original.call(vscode.window, options, task);
    }
    recorded.options = options;
    return task(
      {
        report: (value) => {
          if (value.message !== undefined) {
            recorded.reports.push(value.message);
          }
        },
      },
      new vscode.CancellationTokenSource().token
    );
  };
  return recorded;
}

/** Records the runs of `command` instead of running it; every other command runs as it does. */
function interceptCommand(command: string): { readonly runs: unknown[][]; restore(): void } {
  const commands = vscode.commands as unknown as { executeCommand: (...args: unknown[]) => Thenable<unknown> };
  const original = commands.executeCommand;
  const runs: unknown[][] = [];
  commands.executeCommand = (id: unknown, ...args: unknown[]) => {
    if (id === command) {
      runs.push(args);
      return Promise.resolve(undefined);
    }
    return original.call(vscode.commands, id, ...args);
  };
  return {
    runs,
    restore: () => {
      commands.executeCommand = original;
    },
  };
}

suite("Install over SSH", function () {
  this.timeout(30000);
  // Earlier suites name the built trust-runtime in the workspace's settings, which outrank the user's, so the stand-in
  // goes there and the workspace's own value comes back afterwards.
  let workspaceRuntime: string | undefined;
  let configured = false;
  const configuration = () => vscode.workspace.getConfiguration("trust");

  suiteSetup(async function () {
    if (process.platform === "win32") {
      // The stand-in is a script that starts by its shebang line.
      this.skip();
    }
    fake.folder = fs.mkdtempSync(path.join(os.tmpdir(), "trust-computer-install-"));
    fake.executable = path.join(fake.folder, "trust-runtime");
    fake.scenario = path.join(fake.folder, "scenario.json");
    fake.log = path.join(fake.folder, "log.jsonl");
    fs.writeFileSync(fake.executable, STAND_IN, { mode: 0o755 });
    fs.chmodSync(fake.executable, 0o755);
    fs.writeFileSync(fake.scenario, "{}");
    fs.writeFileSync(fake.log, "");
    workspaceRuntime = configuration().inspect<string>("runtime.executablePath")?.workspaceValue;
    await configuration().update("runtime.executablePath", fake.executable, vscode.ConfigurationTarget.Workspace);
    configured = true;
  });

  suiteTeardown(async () => {
    if (configured) {
      await configuration().update("runtime.executablePath", workspaceRuntime, vscode.ConfigurationTarget.Workspace);
    }
    if (fake.folder) {
      fs.rmSync(fake.folder, { recursive: true, force: true });
    }
  });

  test("the three commands are registered with their titles", async () => {
    // Catches a command that is registered but not contributed (missing from the palette or titled differently), one
    // that is contributed but not registered (its palette entry fails), and one without its activation event.
    const manifest = JSON.parse(
      fs.readFileSync(path.join(__dirname, "../../../package.json"), "utf8")
    ) as {
      activationEvents: string[];
      contributes: { commands: Array<{ command: string; title: string; category?: string }> };
    };
    const expected: Array<[string, string]> = [
      ["trust-lsp.computer.install", "Install truST on a Computer over SSH…"],
      ["trust-lsp.computer.update", "Update truST on a Computer over SSH…"],
      ["trust-lsp.computer.remove", "Remove truST from a Computer over SSH…"],
    ];
    for (const [command, title] of expected) {
      await waitUntil(`${command} to be registered`, async () =>
        (await vscode.commands.getCommands(true)).includes(command)
      );
      const contributed = manifest.contributes.commands.find((entry) => entry.command === command);
      assert.deepStrictEqual(
        { title: contributed?.title, category: contributed?.category },
        { title, category: "truST" },
        `${command} is contributed with its title`
      );
      assert.ok(manifest.activationEvents.includes(`onCommand:${command}`), `${command} activates the extension`);
    }
  });

  test("Search for devices previews without writing and Add runtime keeps its destination", async () => {
    // The old flow went straight to sign-in. It could not draw an empty host, and
    // opening installation from a node asked the user to select the computer again.
    await languageServerReady();
    const saved = new Map<string, unknown>();
    const context = {
      globalState: { get: () => undefined },
      workspaceState: {
        get: (key: string) => saved.get(key),
        update: async (key: string, value: unknown) => { saved.set(key, value); },
      },
    } as unknown as vscode.ExtensionContext;
    playScenario({
      discover: { actions: [{ print: computerDevice("dev:ip:192.168.7.2",
        { name: "BeagleBone", address: "192.168.7.2", via: "usb_network" }, COMPUTER) }] },
    });
    const picks = stubQuickPick();
    try {
      const search = new DeviceSearch();
      type Update = {
        running: boolean;
        result?: { cards: Array<{ label: string; actions: Array<{label: string; ssh: string}> }> };
      };
      const updates: Update[] = [];
      const start = () => search.start(context, () => ({
        computers: workspaceComputers(context), endpoints: [], activeEndpoint: undefined,
      }), message => updates.push(message as Update));
      try {
        start();
        await waitUntil("the finished preview", () => updates.some(m => !m.running));
        assert.deepStrictEqual(runsOf("discover"), [["discover", "--json"]], "one search, all sources");
        const [card] = updates.at(-1)?.result?.cards ?? [];
        assert.strictEqual(card?.label, "BeagleBone", "a stopped simulator must not invalidate discovery");
        assert.strictEqual(card?.actions[0]?.label, "Add host");
        search.dismiss();
        assert.strictEqual(workspaceComputers(context).length, 0, "dismiss must not write");
        updates.length = 0;
        start();
        await waitUntil("a fresh preview", () => updates.some(m => !m.running));
        assert.strictEqual(workspaceComputers(context).length, 0);
        await withDialogs({}, async dialogs => {
          assert.ok(await addComputer(context, card.label, card.actions[0].ssh));
          assert.strictEqual(dialogs.boxes.length, 0, "adding a host must not ask for credentials");
          assert.strictEqual(workspaceComputers(context).length, 1);
        });
        search.refresh();
        await waitUntil("a kept card without a second Add host", () =>
          updates.at(-1)?.result?.cards[0]?.actions.length === 0);
        assert.strictEqual(runsOf("discover").length, 2, "keeping a card never starts a search");
      } finally {
        search.dismiss();
      }
      assert.deepStrictEqual(runsOf("computer"), []);
      const result = await requestCanvasTopology({
        computers: workspaceComputers(context), peers: [], discovered: [], run_mode: "simulate", search_query: "",
      });
      const host = result.fleet?.hosts.find(h => h.computerAddress === "192.168.7.2");
      assert.ok(host?.computerId);
      assert.strictEqual(host.runtimeCount, 0);
      assert.ok(result.fleet?.hosts.some(h => h.hostname === "This computer"));
      const id = host.computerId;
      await withDialogs({}, async dialogs => {
        await installHostRuntime(context, id, {});
        assert.deepStrictEqual(dialogs.boxes.map(b => b.prompt), ["The user who signs in on 192.168.7.2:22"]);
        assert.strictEqual(picks.picks.length, 0);
        assert.strictEqual(workspaceComputers(context).length, 1, "cancel keeps the host");
        await installHostRuntime(context, "stale", {});
        assert.strictEqual(dialogs.boxes.length, 1, "a stale selection never signs in");
        assert.strictEqual(picks.picks.length, 0, "a missing host cannot fall back to another computer");
      });
    } finally {
      picks.restore();
    }
  });

  test("the pick lists the computers that the search finds", async () => {
    // Catches a pick that lists devices that are no computers, lists an updated device twice, keeps a merged device,
    // names a computer by something other than its name or address, hands on the address instead of the find's
    // `params.ssh`, leaves its search running, or asks no user name after a computer was chosen.
    playScenario({
      discover: {
        actions: [
          { print: { event: "source", id: "usb_network", state: "running" } },
          { print: computerDevice("dev:ip:192.168.7.2", { name: "beaglebone", address: "192.168.7.2", ssh: SSH_IDENTIFICATION, via: "usb_network" }, "192.168.7.2:22") },
          { print: computerDevice("dev:ip:192.168.7.9", { address: "192.168.7.9", via: "probe" }, "192.168.7.9:2222") },
          { print: computerDevice("dev:ip:192.168.7.2", { name: "beaglebone-2", address: "192.168.7.2", ssh: SSH_IDENTIFICATION, via: "usb_network" }, "192.168.7.2:22") },
          { print: { event: "device", id: "dev:ip:192.168.7.30", addresses: ["192.168.7.30"], finds: [{ protocol: "modbus_tcp", identity: { kind: "modbus_tcp", name: "Pump" } }] } },
          { print: { event: "merged", id: "dev:ip:192.168.7.9" } },
          { print: computerDevice("dev:ip:10.0.0.4", { name: "pi", address: "10.0.0.4", ssh: "SSH-2.0-dropbear_2022.83", via: "mdns" }, "10.0.0.4:2222") },
          { wait: 30000 },
        ],
      },
    });
    const picks = stubQuickPick();
    try {
      await withDialogs({}, async (dialogs) => {
        const running = vscode.commands.executeCommand("trust-lsp.computer.install");
        const pick = await openedPick(picks.picks);
        // The lines are handled in order, so the last device's item shows that the earlier lines were handled.
        await waitUntil("the last computer in the pick", () => pick.items.some((item) => item.label === "pi"));

        assert.deepStrictEqual(runsOf("discover"), [["discover", "--only", "computer", "--json"]]);
        assert.deepStrictEqual(
          pick.items.map((item) => [item.label, item.description, item.detail]),
          [
            ["Enter an address…", undefined, undefined],
            ["beaglebone-2", "192.168.7.2", SSH_IDENTIFICATION],
            ["pi", "10.0.0.4", "SSH-2.0-dropbear_2022.83"],
          ],
          "the pick holds the address item first, then the computers: the updated one once, the merged one gone, no Modbus device"
        );
        assert.ok(
          pick.itemHistory.some((items) =>
            items.some(
              (item) =>
                item.label === "192.168.7.9" && item.description === "192.168.7.9" && item.detail === undefined
            )
          ),
          "a computer without a name shows its address as the label, and no detail without an SSH identification"
        );
        assert.strictEqual(pick.busy, true, "the pick is busy while the search runs");

        pick.accept(pick.items[2]);
        await running;
        assert.deepStrictEqual(
          dialogs.boxes.map((box) => box.prompt),
          ["The user who signs in on 10.0.0.4:2222"],
          "the user is asked for the computer's `params.ssh`, and nothing else is asked before it is answered"
        );
        assert.deepStrictEqual(runsOf("computer"), [], "dismissing the user name runs nothing");
        await waitUntil("the search to be stopped", () =>
          logEntries().some((entry) => entry.signal === "SIGTERM" && entry.command === "discover")
        );
        assert.ok(pick.disposed, "the pick is closed once a computer is chosen");
      });
    } finally {
      picks.restore();
    }
  });

  test("Enter an address… asks for the address and uses it trimmed", async () => {
    // Catches an address box that is not asked after Enter an address…, a typed address that keeps its spaces or is
    // checked by the extension, an install that ignores the typed runtime name, and a pick that stays busy after its
    // search ended on its own.
    playScenario({
      discover: { actions: [] },
      computer: {
        actions: [{ print: { result: "failed", step: "connect", error: "The computer did not answer." } }],
        exit: 1,
      },
    });
    const picks = stubQuickPick();
    try {
      await withDialogs(
        {
          box: (options) =>
            options.prompt === ADDRESS_PROMPT ? "  10.0.0.9:2222 " : options.prompt?.startsWith("The user") ? "pi" : "plc2",
        },
        async (dialogs) => {
          const running = vscode.commands.executeCommand("trust-lsp.computer.install");
          const pick = await openedPick(picks.picks);
          await waitUntil("the end of the search", () => pick.busyHistory.includes(true) && !pick.busy);
          assert.deepStrictEqual(
            pick.items.map((item) => item.label),
            ["Enter an address…"],
            "a search that finds nothing leaves the address item"
          );
          pick.accept(pick.items[0]);
          await running;
          assert.deepStrictEqual(dialogs.boxes.map((box) => box.prompt), [
            ADDRESS_PROMPT,
            "The user who signs in on 10.0.0.9:2222",
            RUNTIME_NAME_PROMPT,
          ]);
          assert.deepStrictEqual(runsOf("computer"), [
            ["computer", "install", "--ssh", "pi@10.0.0.9:2222", "--name", "plc2", "--json"],
          ]);
          assert.deepStrictEqual(dialogs.errors, ["The computer did not answer."]);
        }
      );
    } finally {
      picks.restore();
    }
  });

  test("a hidden pick stops the search and ends the command", async () => {
    // Catches a search that keeps running after Escape (for the rest of its ten seconds, and its process with it), and
    // a command that goes on to ask for a user after the pick was dismissed.
    playScenario({
      discover: {
        actions: [
          { print: computerDevice("dev:ip:10.0.0.4", { name: "pi", address: "10.0.0.4", via: "mdns" }, "10.0.0.4:22") },
          { wait: 30000 },
        ],
      },
    });
    const picks = stubQuickPick();
    try {
      await withDialogs({}, async (dialogs) => {
        const running = vscode.commands.executeCommand("trust-lsp.computer.remove");
        const pick = await openedPick(picks.picks);
        await waitUntil("the computer in the pick", () => pick.items.some((item) => item.label === "pi"));
        pick.hide();
        await running;
        assert.deepStrictEqual(dialogs.boxes, [], "no question follows a dismissed pick");
        assert.deepStrictEqual(dialogs.warnings, [], "no removal is confirmed after a dismissed pick");
        assert.deepStrictEqual(runsOf("computer"), []);
        await waitUntil("the search to be stopped", () =>
          logEntries().some((entry) => entry.signal === "SIGTERM" && entry.command === "discover")
        );
      });
    } finally {
      picks.restore();
    }
  });

  test("a removal asks whether the projects go too", async () => {
    // Catches a removal that runs without asking, one that always (or never) adds --delete-projects, one that runs after
    // the dialog was dismissed, and one that asks for a runtime name, which only an install has.
    const removed = "truST is removed from 192.168.7.2:22.";
    const cases: Array<[string, string[]]> = [
      ["Remove truST", ["computer", "remove", "--ssh", "debian@192.168.7.2:22", "--json"]],
      [
        "Remove truST and its projects",
        ["computer", "remove", "--ssh", "debian@192.168.7.2:22", "--delete-projects", "--json"],
      ],
    ];
    for (const [button, argv] of cases) {
      playScenario({
        computer: {
          actions: [
            { print: { step: "remove", state: "started", text: "Removing truST from 192.168.7.2:22" } },
            { print: { result: "removed", text: removed } },
          ],
        },
      });
      await withDialogs({ box: () => "debian", warning: () => button }, async (dialogs) => {
        await vscode.commands.executeCommand("trust-lsp.computer.remove", { ssh: COMPUTER });
        assert.deepStrictEqual(
          dialogs.warnings,
          [
            {
              message: "Remove truST from 192.168.7.2:22?",
              options: { modal: true, detail: REMOVE_DETAIL },
              buttons: ["Remove truST", "Remove truST and its projects"],
            },
          ],
          `${button}: the removal is asked in a modal dialog with both buttons`
        );
        assert.deepStrictEqual(runsOf("computer"), [argv], `${button}: the arguments of the removal`);
        assert.deepStrictEqual(dialogs.infos, [{ message: removed, buttons: [] }], `${button}: the result's text`);
        assert.deepStrictEqual(
          dialogs.boxes.map((box) => box.prompt),
          ["The user who signs in on 192.168.7.2:22"],
          `${button}: only the user is asked`
        );
      });
    }

    playScenario({});
    await withDialogs({ box: () => "debian", warning: () => undefined }, async (dialogs) => {
      await vscode.commands.executeCommand("trust-lsp.computer.remove", { ssh: COMPUTER });
      assert.strictEqual(dialogs.warnings.length, 1, "the dialog was shown");
      assert.deepStrictEqual(runsOf("computer"), [], "a dismissed dialog runs nothing");
      assert.deepStrictEqual(dialogs.infos, []);
      assert.deepStrictEqual(dialogs.errors, []);
    });
  });

  test("an update asks no pick and no runtime name, and shows its text", async () => {
    // Catches an update that opens the computer pick although it was given the computer, one that asks for a runtime
    // name, one that adds an install's or a removal's arguments, and one that shows other words than the result's text.
    const updated = "The runtime plc runs truST 0.46.1 on 192.168.7.2.";
    playScenario({
      computer: {
        actions: [
          { print: { step: "check", state: "started", text: "Checking truST on 192.168.7.2" } },
          { print: { result: "updated", version: "0.46.1", text: updated } },
        ],
      },
    });
    const picks = stubQuickPick();
    try {
      await withDialogs({ box: () => "debian" }, async (dialogs) => {
        await vscode.commands.executeCommand("trust-lsp.computer.update", { ssh: COMPUTER });
        assert.strictEqual(picks.picks.length, 0, "a command given its computer shows no pick");
        assert.deepStrictEqual(runsOf("discover"), [], "and does not search");
        assert.deepStrictEqual(runsOf("computer"), [
          ["computer", "update", "--ssh", "debian@192.168.7.2:22", "--json"],
        ]);
        assert.deepStrictEqual(
          dialogs.boxes.map((box) => box.prompt),
          ["The user who signs in on 192.168.7.2:22"]
        );
        assert.deepStrictEqual(dialogs.infos, [{ message: updated, buttons: [] }]);
      });
    } finally {
      picks.restore();
    }
  });

  test("a command proposes the user name that signed in last", async () => {
    // Catches a user name box that starts empty every time, and one that keeps the first user name for good.
    const refused: Scenario = {
      computer: { actions: [{ print: { result: "failed", step: "connect", error: "The computer did not answer." } }] },
    };
    const proposed: Array<string | undefined> = [];
    for (const user of ["alice", "bob", "carol"]) {
      playScenario(refused);
      await withDialogs(
        {
          box: (options) => {
            proposed.push(options.value);
            return user;
          },
        },
        async () => {
          await vscode.commands.executeCommand("trust-lsp.computer.update", { ssh: COMPUTER });
        }
      );
      // VS Code's globalState shows the value from before a write for about 150 ms after a second write.
      await delay(500);
    }
    assert.strictEqual(proposed[1], "alice", "the second command proposes the first command's user");
    assert.strictEqual(proposed[2], "bob", "the third command proposes the second command's user");
  });

  test("an install answers the questions and keeps the token", async () => {
    // Catches an install that answers a question without asking the user, that answers a dismissed host key or password
    // as accepted, that shows words of its own instead of the lines' `text`, that loses the token or never stores it for
    // the endpoint, that does not join the fleet, or that shows the install's end without offering Devices & Connections.
    await languageServerReady();
    const scope = vscode.workspace.workspaceFolders?.[0]?.uri;
    const fleetBefore = getTrustConfiguration(scope).inspect<string[]>("runtime.fleetEndpoints")?.workspaceValue;
    const passwordText = "Password of debian on 192.168.7.2";
    const installedText = "The runtime plc runs truST 0.46.0 on 192.168.7.2.";
    playScenario({
      computer: {
        actions: [
          { print: { step: "connect", state: "started", text: "Connecting to 192.168.7.2 on port 22" } },
          { print: { step: "connect", state: "done" } },
          { print: { ask: "host_key", computer: "192.168.7.2:22", fingerprint: "SHA256:abc123", text: HOST_KEY_TEXT } },
          { read: true },
          { print: { ask: "password", user: "debian", computer: "192.168.7.2:22", text: passwordText } },
          { read: true },
          { print: { step: "sign_in", state: "started", text: "Signing in as debian" } },
          { print: "this line is not JSON" },
          { print: { step: "package", state: "started", text: "Packaging truST 0.46.0" } },
          { print: { step: "package", bytes: 2, total: 3 } },
          { print: { step: "send", state: "started", text: "Sending truST to 192.168.7.2" } },
          { print: { step: "send", bytes: 7, total: null } },
          {
            print: {
              result: "installed",
              runtime: "plc",
              endpoint: ENDPOINT,
              cert_sha256: "ab12cd34",
              token: "tok-123",
              version: "0.46.0",
              text: installedText,
            },
          },
        ],
      },
    });
    const progress = stubProgress("Installing truST on 192.168.7.2:22");
    const opened = interceptCommand(OPEN_DEVICES_COMMAND);
    try {
      await withDialogs(
        {
          box: (options) =>
            options.password ? "s3cret" : options.prompt?.startsWith("The user") ? "debian" : "",
          warning: () => "Trust and sign in",
          info: (buttons) => buttons[0],
        },
        async (dialogs) => {
          await vscode.commands.executeCommand("trust-lsp.computer.install", { ssh: COMPUTER });

          assert.deepStrictEqual(runsOf("computer"), [
            ["computer", "install", "--ssh", "debian@192.168.7.2:22", "--json"],
          ]);
          assert.deepStrictEqual(
            answersTo("computer"),
            ['{"host_key":true}', '{"password":"s3cret"}'],
            "the answers: the host key trusted, then the password as typed"
          );
          assert.deepStrictEqual(
            dialogs.warnings,
            [{ message: HOST_KEY_TEXT, options: { modal: true }, buttons: ["Trust and sign in"] }],
            "the host key question is the line's text in a modal dialog with Trust and sign in"
          );
          assert.deepStrictEqual(dialogs.boxes.map((box) => box.prompt), [
            "The user who signs in on 192.168.7.2:22",
            RUNTIME_NAME_PROMPT,
            passwordText,
          ]);
          assert.deepStrictEqual(
            dialogs.boxes[2],
            { password: true, prompt: passwordText, ignoreFocusOut: true },
            "the password is asked in a masked box that a click elsewhere does not close"
          );
          assert.deepStrictEqual(
            progress.options,
            {
              location: vscode.ProgressLocation.Notification,
              title: "Installing truST on 192.168.7.2:22",
              cancellable: false,
            },
            "the notification cannot be cancelled"
          );
          assert.deepStrictEqual(
            progress.reports,
            [
              "Connecting to 192.168.7.2 on port 22",
              "Signing in as debian",
              "Packaging truST 0.46.0",
              "Packaging truST 0.46.0 (66 %)",
              "Sending truST to 192.168.7.2",
            ],
            "each started step's text, and the share of the package that is done (2 of 3 is 66 %); no share without a total"
          );
          assert.deepStrictEqual(dialogs.errors, []);
          assert.deepStrictEqual(dialogs.infos, [
            { message: installedText, buttons: ["Show in Devices & Connections"] },
          ]);
          assert.deepStrictEqual(opened.runs, [[]], "Show in Devices & Connections opens Devices & Connections");
        }
      );
      assert.strictEqual(
        await getControlAuthToken(ENDPOINT),
        "tok-123",
        "the token is stored for the runtime's control endpoint"
      );
      assert.ok(
        getTrustConfiguration(scope).get<string[]>("runtime.fleetEndpoints", [])?.includes(ENDPOINT),
        "the runtime's tls:// endpoint joined the fleet"
      );
    } finally {
      progress.restore();
      opened.restore();
      await setControlAuthToken(ENDPOINT, "");
      await getTrustConfiguration(scope).update(
        "runtime.fleetEndpoints",
        fleetBefore,
        vscode.ConfigurationTarget.Workspace
      );
    }
  });

  test("a refused host key answers false and shows the failure", async () => {
    // Catches a dismissed host key question that is answered as trusted (or not answered, which hangs the install), and
    // a failure that is not shown, or shown in other words than the result's `error`.
    const failed = "The host key of 192.168.7.2 was not trusted, so nothing was changed.";
    playScenario({
      computer: {
        actions: [
          { print: { step: "connect", state: "started", text: "Connecting to 192.168.7.2 on port 22" } },
          { print: { ask: "host_key", computer: "192.168.7.2:22", fingerprint: "SHA256:abc123", text: HOST_KEY_TEXT } },
          { read: true },
          { print: { result: "failed", step: "connect", error: failed } },
        ],
        exit: 1,
      },
    });
    await withDialogs(
      {
        box: (options) => (options.prompt?.startsWith("The user") ? "debian" : ""),
        warning: () => undefined,
      },
      async (dialogs) => {
        await vscode.commands.executeCommand("trust-lsp.computer.install", { ssh: COMPUTER });
        assert.deepStrictEqual(answersTo("computer"), ['{"host_key":false}']);
        assert.deepStrictEqual(dialogs.errors, [failed]);
        assert.deepStrictEqual(dialogs.infos, [], "a failed install shows no result");
        assert.strictEqual(await getControlAuthToken(ENDPOINT), undefined, "a failed install stores no token");
      }
    );
  });

  test("a computer command that ends without a result shows its error output", async () => {
    // Catches an install that ends silently when trust-runtime refuses its arguments (exit status 1, its reason on
    // standard error, no JSON line), and one that shows other words than the reason.
    playScenario({ computer: { stderr: "the address 192.168.7.2:99999 is not valid\n", exit: 1 } });
    await withDialogs(
      { box: (options) => (options.prompt?.startsWith("The user") ? "debian" : "") },
      async (dialogs) => {
        await vscode.commands.executeCommand("trust-lsp.computer.install", { ssh: "192.168.7.2:99999" });
        assert.deepStrictEqual(runsOf("computer"), [
          ["computer", "install", "--ssh", "debian@192.168.7.2:99999", "--json"],
        ]);
        assert.deepStrictEqual(dialogs.errors, ["the address 192.168.7.2:99999 is not valid"]);
        assert.deepStrictEqual(dialogs.infos, []);
      }
    );
  });

  test("a computer command that ends without a result or error output names its status", async () => {
    // Catches a command that ends silently when trust-runtime exits with a status and says nothing.
    playScenario({ computer: { exit: 3 } });
    await withDialogs({ box: () => "debian" }, async (dialogs) => {
      await vscode.commands.executeCommand("trust-lsp.computer.update", { ssh: COMPUTER });
      assert.deepStrictEqual(dialogs.errors, ["trust-runtime ended with status 3"]);
    });
  });

  test("a computer command that cannot start shows why", async () => {
    // Catches a command that waits for ever on its progress notification, or says nothing, when trust-runtime cannot be
    // started at all.
    const missing = path.join(fake.folder, "missing", "trust-runtime");
    await configuration().update("runtime.executablePath", missing, vscode.ConfigurationTarget.Workspace);
    try {
      await withDialogs({ box: () => "debian" }, async (dialogs) => {
        await vscode.commands.executeCommand("trust-lsp.computer.update", { ssh: COMPUTER });
        assert.strictEqual(dialogs.errors.length, 1);
        assert.ok(
          dialogs.errors[0].includes("ENOENT") && dialogs.errors[0].includes(missing),
          `the error names the missing executable: ${dialogs.errors[0]}`
        );
      });
    } finally {
      await configuration().update("runtime.executablePath", fake.executable, vscode.ConfigurationTarget.Workspace);
    }
  });

  test("the new search and contextual actions reach the host without old toolbar shortcuts", () => {
    for (const type of ["searchDevices", "dismissSearch", "addComputer", "installHostRuntime", "installChip"]) {
      const message = { type };
      assert.strictEqual(decodeCanvasMessage(message), message);
    }
    for (const type of ["installOverSsh", "searchHosts"]) assert.strictEqual(decodeCanvasMessage({ type }), undefined);
  });

  test("automatic inventory listens for runtimes only and never adds targets or starts a full scan", async () => {
    const context = { globalState: { get: () => undefined } } as unknown as vscode.ExtensionContext;
    const search = new DeviceSearch();
    const line = { event: "device", id: "runtime:Mixer", finds: [
      { protocol: "trust_runtime", identity: { name: "Mixer", control: "tcp://192.0.2.12:9901" } },
    ] };
    playScenario({ discover: { actions: [{ print: line }] } });
    let draws = 0;
    try {
      search.observe(context, () => { draws++; });
      search.observe(context, () => { draws++; });
      await waitUntil("the automatic inventory", () => draws === 1);
      assert.deepStrictEqual(runsOf("discover"), [["discover", "--only", "trust_runtime", "--deadline-ms", "3000", "--json"]]);
      assert.deepStrictEqual(search.inventory, [JSON.stringify(line)]);
      assert.deepStrictEqual(runsOf("computer"), []);
    } finally {
      search.dispose();
    }
    assert.deepStrictEqual(search.inventory, []);
  });

  test("cancel stops an active device search and ignores late replies", async () => {
    await languageServerReady();
    playScenario({ discover: { actions: [{ print: { event: "source", id: "usb", state: "searching" } }, { wait: 15000 }] } });
    const search = new DeviceSearch();
    const updates: unknown[] = [];
    const context = { globalState: { get: () => undefined } } as unknown as vscode.ExtensionContext;
    try {
      search.start(context, () => ({ computers: [], endpoints: [] }), data => updates.push(data));
      await waitUntil("a live result before completion", () => updates.length > 0);
      search.dismiss();
      await waitUntil("the child to stop", () => logEntries().some(line => line.signal === "SIGTERM"));
      assert.strictEqual(updates.length, 1, "the dismissed preview must stay closed");
      assert.deepStrictEqual(runsOf("computer"), []);
    } finally {
      search.dismiss();
    }
  });
});
