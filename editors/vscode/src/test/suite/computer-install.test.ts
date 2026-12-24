// Specification 25 §5.2, "Install over SSH" (specification 34, TARGET-04 and TARGET-11): the canvas installs truST on a
// computer and on a chip, and two commands update and remove it. `trust-runtime` does the work and talks in JSON lines;
// the extension shows what they say and answers their questions. The command here is a stand-in script that answers as
// trust-runtime does (specification 34, "Command line"): it plays the scenario that a test wrote beside it, and logs how
// it was called and what it read from its standard input. The token store is the extension's own.
import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";

import {
  forgetInstallation,
  installations,
  installOnChip,
  installOnComputer,
  onDidChangeInstallations,
} from "../../computerInstall";
import { getControlAuthToken, setControlAuthToken } from "../../runtimeAuth";

/** The computer that the commands are given, and the control endpoint of the runtime that an install of it reports. */
const COMPUTER = "192.168.7.2:22";
const ENDPOINT = "tls://192.168.7.2:9901";
const OPEN_DEVICES_COMMAND = "trust-lsp.networkCanvas.open";
const ADDRESS_PROMPT = "The computer's address, with :<port> when SSH listens on another port than 22";
const REMOVE_DETAIL =
  "Its runtimes stop and their services are removed. Their projects and retained values stay unless you choose Remove truST and its projects.";
const HOST_KEY_TEXT =
  "The authenticity of 192.168.7.2 can't be established. Its SHA256 fingerprint is SHA256:abc123. Trust it and sign in?";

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

/** What the stand-in plays for `trust-runtime computer` and for `trust-runtime firmware`. */
interface Scenario {
  readonly computer?: Run;
  readonly firmware?: Run;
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

/** What the extension's own context gives the installer: nobody signed in before. */
const host = {
  globalState: { get: () => undefined, update: async () => undefined },
} as unknown as vscode.ExtensionContext;

/** Follows what the canvas shows of an installation, and the runtimes that join it. */
function watched() {
  const steps: string[] = [];
  const runtimes: unknown[][] = [];
  const listener = onDidChangeInstallations(() => {
    for (const { step, failure } of installations()) {
      if (failure === undefined) {
        steps.push(step);
      }
    }
  });
  return {
    steps,
    joined: { runtimes, add: async (...runtime: unknown[]) => void runtimes.push(runtime) },
    stop: () => {
      listener.dispose();
      installations().forEach((left) => forgetInstallation(left.computer));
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

  test("installing starts on the canvas", async () => {
    // Catches a second way to install, with questions of its own (owner, 19 December 2026: no steps in the palette).
    playScenario({});
    const opened = interceptCommand(OPEN_DEVICES_COMMAND);
    try {
      await withDialogs({}, async (dialogs) => {
        await vscode.commands.executeCommand("trust-lsp.computer.install");
        assert.deepStrictEqual(opened.runs, [[{ pane: "add" }]], "the canvas opens where something is added");
        assert.deepStrictEqual(dialogs.boxes, []);
        assert.deepStrictEqual(runsOf("computer"), []);
      });
    } finally {
      opened.restore();
    }
  });

  test("an update asks for the computer's address and uses it trimmed", async () => {
    // Catches a typed address that keeps its spaces or that the extension checks, and an update that stops the programs
    // of a computer without a question.
    playScenario({
      computer: {
        actions: [{ print: { result: "failed", step: "connect", error: "The computer did not answer." } }],
        exit: 1,
      },
    });
    const box = (options: vscode.InputBoxOptions): string => (options.prompt === ADDRESS_PROMPT ? "  10.0.0.9:2222 " : "pi");
    await withDialogs({ box, warning: () => undefined }, async (dialogs) => {
      await vscode.commands.executeCommand("trust-lsp.computer.update");
      assert.deepStrictEqual(runsOf("computer"), [], "without a yes nothing stops");
      const [asked] = dialogs.warnings;
      assert.strictEqual(asked?.message, "Update truST on 10.0.0.9:2222?");
      assert.match(String(asked?.options?.detail), /^Every program that runs there stops\. Download each one again/);
    });
    await withDialogs(
      { box, warning: () => "Update truST" },
      async (dialogs) => {
        await vscode.commands.executeCommand("trust-lsp.computer.update");
        assert.deepStrictEqual(dialogs.boxes.map((box) => box.prompt), [
          ADDRESS_PROMPT,
          "The user who signs in on 10.0.0.9:2222",
        ]);
        assert.deepStrictEqual(runsOf("computer"), [["computer", "update", "--ssh", "pi@10.0.0.9:2222", "--json"]]);
        assert.deepStrictEqual(dialogs.errors, ["The computer did not answer."]);
      }
    );
  });

  test("a dismissed address ends the command", async () => {
    // Catches a command that goes on to ask for a user after its first question was dismissed.
    playScenario({});
    await withDialogs({}, async (dialogs) => {
      await vscode.commands.executeCommand("trust-lsp.computer.remove");
      assert.deepStrictEqual(dialogs.boxes.map((box) => box.prompt), [ADDRESS_PROMPT]);
      assert.deepStrictEqual(dialogs.warnings, [], "no removal is confirmed");
      assert.deepStrictEqual(runsOf("computer"), []);
    });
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

  test("an update of a given computer asks only for the user, and shows its text", async () => {
    // Catches an update that asks for the address although it was given the computer, one that adds a removal's
    // arguments, and one that shows other words than the result's text.
    const updated = "The runtime plc runs truST 0.46.1 on 192.168.7.2.";
    playScenario({
      computer: {
        actions: [
          { print: { step: "check", state: "started", text: "Checking truST on 192.168.7.2" } },
          { print: { result: "updated", version: "0.46.1", text: updated } },
        ],
      },
    });
    const title = "Updating truST on 192.168.7.2:22";
    const progress = stubProgress(title);
    try {
      await withDialogs({ box: () => "debian" }, async (dialogs) => {
        await vscode.commands.executeCommand("trust-lsp.computer.update", { ssh: COMPUTER });
        assert.deepStrictEqual(runsOf("computer"), [
          ["computer", "update", "--ssh", "debian@192.168.7.2:22", "--json"],
        ]);
        assert.deepStrictEqual(
          dialogs.boxes.map((box) => box.prompt),
          ["The user who signs in on 192.168.7.2:22"]
        );
        assert.deepStrictEqual(dialogs.infos, [{ message: updated, buttons: [] }]);
      });
      const location = vscode.ProgressLocation.Notification;
      assert.deepStrictEqual(progress.options, { location, title, cancellable: false }, "it cannot be cancelled");
      assert.deepStrictEqual(progress.reports, ["Checking truST on 192.168.7.2"]);
    } finally {
      progress.restore();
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

  test("an install shows how far it is, answers the questions and keeps the token", async () => {
    // Catches an install that answers a question without asking the user, that answers a dismissed host key or password
    // as accepted, that shows words of its own instead of the lines' `text`, that loses the token or never stores it for
    // the endpoint, or that does not put the runtime on the canvas.
    const passwordText = "Password of debian on 192.168.7.2";
    playScenario({
      computer: {
        actions: [
          { print: { step: "connect", state: "started", text: "Connecting to 192.168.7.2 on port 22" } },
          { print: { step: "connect", state: "done" } },
          { print: { ask: "host_key", computer: COMPUTER, fingerprint: "SHA256:abc123", text: HOST_KEY_TEXT } },
          { read: true },
          { print: { ask: "password", user: "debian", computer: COMPUTER, text: passwordText } },
          { read: true },
          { print: { step: "sign_in", state: "started", text: "Signing in as debian" } },
          { print: "this line is not JSON" },
          { print: { step: "package", state: "started", text: "Packaging truST 0.46.0" } },
          { print: { step: "package", bytes: 2, total: 3 } },
          { print: { step: "send", state: "started", text: "Sending truST to 192.168.7.2" } },
          { print: { step: "send", bytes: 7, total: null } },
          { print: { result: "installed", runtime: "plc", endpoint: ENDPOINT, token: "tok-123", version: "0.46.0" } },
        ],
      },
    });
    const { steps, joined, stop } = watched();
    try {
      await withDialogs(
        { box: (options) => (options.password ? "s3cret" : ""), warning: () => "Trust and sign in" },
        async (dialogs) => {
          await installOnComputer(host, { computer: "192.168.7.2", ssh: `debian@${COMPUTER}`, name: "plc" }, joined.add);
          assert.deepStrictEqual(runsOf("computer"), [
            ["computer", "install", "--ssh", "debian@192.168.7.2:22", "--name", "plc", "--json"],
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
          assert.deepStrictEqual(
            dialogs.boxes,
            [{ password: true, prompt: passwordText, ignoreFocusOut: true }],
            "the password is asked in a masked box that a click elsewhere does not close"
          );
          assert.deepStrictEqual(
            steps,
            [
              "",
              "Connecting to 192.168.7.2 on port 22",
              "Signing in as debian",
              "Packaging truST 0.46.0",
              "Packaging truST 0.46.0 (66 %)",
              "Sending truST to 192.168.7.2",
            ],
            "each started step's text, and the share that is done (2 of 3 is 66 %); no share without a total"
          );
          assert.deepStrictEqual(dialogs.errors, []);
        }
      );
      // Catches a card that takes the name of the first program: what a runtime reports of itself follows its program
      // (specification 11 §6.8.1), so the name that the user typed has to stay with it.
      assert.deepStrictEqual(
        joined.runtimes,
        [["192.168.7.2", ENDPOINT, { label: "plc" }]],
        "the runtime joins the canvas on its computer, under its name"
      );
      assert.deepStrictEqual(installations(), [], "and the installation is no longer shown");
      assert.strictEqual(await getControlAuthToken(ENDPOINT), "tok-123", "the token is kept for its control endpoint");
    } finally {
      stop();
      await setControlAuthToken(ENDPOINT, "");
    }
  });

  test("an install on a chip hands over what the form asked, and keeps its token for the cable and the network", async () => {
    // Specification 34 TARGET-04. Catches a Wi-Fi password among the arguments, which every program of the computer may
    // read, or asked for again; a token that only the network's endpoint has; and a name or a note that gets lost.
    const usb = "serial:///dev/ttyACM7";
    playScenario({
      firmware: {
        actions: [
          { print: { step: "write", state: "started", text: "Writing truST" } },
          { print: { ask: "password", text: "Password of the Wi-Fi network plant" } },
          { read: true },
          { print: { result: "installed", chip: "esp32c6", usb, endpoint: ENDPOINT, token: "tok-chip", note: "Join it." } },
        ],
      },
    });
    const { steps, joined, stop } = watched();
    try {
      await withDialogs({}, async (dialogs) => {
        await installOnChip(
          host,
          {
            computer: "esp32c6@/dev/ttyACM7",
            chip: { chip: "esp32c6", port: "/dev/ttyACM7", name: "Mixer", wifi: "plant", reset: true, folder: "/tmp/build" },
          },
          "s3cret-wifi",
          joined.add
        );
        assert.deepStrictEqual(runsOf("firmware"), [
          [
            "firmware", "install", "--json", "--chip", "esp32c6", "--port", "/dev/ttyACM7", "--name", "Mixer",
            "--wifi", "plant", "--reset-settings", "--", "/tmp/build",
          ],
        ]);
        assert.deepStrictEqual(answersTo("firmware"), ['{"password":"s3cret-wifi"}']);
        assert.deepStrictEqual(dialogs.boxes, [], "what the form asked is not asked again");
      });
      assert.deepStrictEqual(steps, ["", "Writing truST"]);
      assert.deepStrictEqual(joined.runtimes, [["", ENDPOINT, { label: "Mixer", note: "Join it." }]]);
      assert.strictEqual(await getControlAuthToken(ENDPOINT), "tok-chip");
      assert.strictEqual(await getControlAuthToken(usb), "tok-chip");
    } finally {
      stop();
      await setControlAuthToken(ENDPOINT, "");
      await setControlAuthToken(usb, "");
    }
  });

  test("a refused host key answers false, and the canvas keeps the failure", async () => {
    // Catches a dismissed host key question that is answered as trusted (or not answered, which hangs the install), and
    // a failure that is not shown, or shown in other words than the result's `error`.
    const failed = "The host key of 192.168.7.2 was not trusted, so nothing was changed.";
    playScenario({
      computer: {
        actions: [
          { print: { ask: "host_key", computer: COMPUTER, fingerprint: "SHA256:abc123", text: HOST_KEY_TEXT } },
          { read: true },
          { print: { result: "failed", step: "connect", error: failed } },
        ],
        exit: 1,
      },
    });
    const { joined, stop } = watched();
    try {
      await withDialogs({ warning: () => undefined }, async () => {
        await installOnComputer(host, { computer: "192.168.7.2", ssh: `debian@${COMPUTER}`, name: "plc" }, joined.add);
      });
      assert.deepStrictEqual(answersTo("computer"), ['{"host_key":false}']);
      assert.deepStrictEqual(installations(), [{ computer: "192.168.7.2", step: "", failure: failed }]);
      assert.deepStrictEqual(joined.runtimes, []);
      assert.strictEqual(await getControlAuthToken(ENDPOINT), undefined, "a failed install stores no token");
    } finally {
      stop();
    }
  });

  test("a computer command that ends without a result shows its error output", async () => {
    // Catches an update that ends silently when trust-runtime refuses its arguments (exit status 1, its reason on
    // standard error, no JSON line), and one that shows other words than the reason.
    playScenario({ computer: { stderr: "the address 192.168.7.2:99999 is not valid\n", exit: 1 } });
    await withDialogs(
      { box: (options) => (options.prompt?.startsWith("The user") ? "debian" : "") },
      async (dialogs) => {
        await vscode.commands.executeCommand("trust-lsp.computer.update", { ssh: "192.168.7.2:99999" });
        assert.deepStrictEqual(runsOf("computer"), [
          ["computer", "update", "--ssh", "debian@192.168.7.2:99999", "--json"],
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

});
