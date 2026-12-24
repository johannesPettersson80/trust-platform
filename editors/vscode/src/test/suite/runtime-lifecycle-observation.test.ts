import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { createRequire } from "module";
import * as vm from "vm";
import * as vscode from "vscode";
import { projectRequest } from "../../projectRequest";

/** Execute the real lifecycle module with only the editor's event transport
 * replaced. No runtime values or lifecycle ordering are implemented here. */
export function harness(unavailableReplies = 0) {
  const callbacks: Record<string, (event: any) => void> = {};
  const noop = () => ({ dispose() {} });
  const subscriptions: vscode.Disposable[] = [];
  const subscribe = (name: string) => {
    const emitter = new vscode.EventEmitter<any>();
    subscriptions.push(emitter);
    callbacks[name] = (event) => emitter.fire(event);
    return emitter.event;
  };
  const commands = new Map<string, (...args: any[]) => Promise<boolean>>();
  const debug: any = { activeDebugSession: undefined,
    registerDebugAdapterDescriptorFactory: noop, registerDebugConfigurationProvider: noop, registerDebugAdapterTrackerFactory: noop,
    onDidReceiveDebugSessionCustomEvent: subscribe("io"), onDidStartDebugSession: subscribe("start"),
    onDidTerminateDebugSession: subscribe("end"), onDidChangeActiveDebugSession: subscribe("active") };
  const api = {
    EventEmitter: vscode.EventEmitter, debug, workspace: { onDidChangeConfiguration: noop },
    window: { onDidChangeActiveTextEditor: noop },
    ExtensionMode: vscode.ExtensionMode,
    DebugConfigurationProviderTriggerKind: vscode.DebugConfigurationProviderTriggerKind,
    commands: {
      registerCommand: (id: string, handler: () => Promise<boolean>) => { commands.set(id, handler); return noop(); },
      executeCommand: (id: string, ...args: unknown[]) => commands.get(id)!(...args),
    },
  };
  const filename = path.resolve(__dirname, "../../runtimeLifecycle.js");
  const nativeRequire = createRequire(filename);
  const type = nativeRequire("./debug/configuration").DEBUG_TYPE;
  const config = {
    DEBUG_TYPE: type, debugChannel: () => ({ appendLine() {} }), initializeDebugConfigurationState() {},
    captureStructuredTextEditor() {}, markSessionProgram() {}, clearSessionProgram() {},
  };
  function load(file: string): any {
    const module = { exports: {} as any };
    vm.runInNewContext(fs.readFileSync(file, "utf8"), { module, exports: module.exports,
      require: (name: string) => {
        if (name === "vscode") return api;
        if (name === "./debug/configuration") return config;
        if (name === "./simulatorLifecycle" && unavailableReplies) return load(nativeRequire.resolve(name));
        if (name === "./projectRequest" && unavailableReplies) {
          // Interrupt only this VM's transport. Every successful answer still comes from Rust.
          return { projectRequest: (...args: Parameters<typeof projectRequest>) => {
            if (unavailableReplies > 0) {
              unavailableReplies--;
              return Promise.resolve({ ok: false, error: "server starting" });
            }
            return projectRequest(...args);
          } };
        }
        return nativeRequire(name);
      },
      __filename: file, __dirname: path.dirname(file), process, console, setTimeout, clearTimeout,
      setInterval, clearInterval }, { filename: file });
    return module.exports;
  }
  const service = load(filename).runtimeLifecycleService;
  load(path.resolve(__dirname, "../../debug.js")).registerDebugAdapter({ subscriptions });
  service.register({ subscriptions });
  const start = (id: string, request = "launch", simulatorLaunchId?: string, customRequest: () => Promise<unknown> = async () => ({}), endpoint?: string) => {
    const session = { id, type, configuration: { request, simulatorLaunchId, endpoint }, customRequest };
    debug.activeDebugSession = session; callbacks.start(session); return session;
  };
  const end = (session: ReturnType<typeof start>) => {
    if (debug.activeDebugSession === session) debug.activeDebugSession = undefined;
    callbacks.end(session);
  };
  const send = (session: unknown, scan: number) => callbacks.io({ session, event: "stIoState",
    body: { scan, inputs: [{ address: "%IL0", value: String(scan) }], outputs: [], memory: [] } });
  const idle = (): Promise<void> => service.lifecycle.idle();
  const attach = (id: string, endpoint: string) => start(id, "attach", undefined, undefined, endpoint);
  return { service, start, attach, send, end, debug, commands, idle, dispose: () => subscriptions.forEach(subscription => subscription.dispose()) };
}

export async function activateLifecycle(): Promise<void> {
  await vscode.extensions.getExtension("trust-platform.trust-lsp")!.activate();
  const answer = await projectRequest("trust-lsp.runTargets", { action: "simulatorLifecycle", state: {}, event: { kind: "clearFailure" } });
  assert.ok(answer.ok, "the running language server supports the lifecycle reducer");
}

suite("Runtime lifecycle I/O observations", () => {
  suiteSetup(async function () {
    this.timeout(60_000);
    await activateLifecycle();
  });

  test("the selected endpoint keeps its attachment when another session takes focus", async () => {
    const h = harness();
    try {
      const target = "tcp://127.0.0.1:3100";
      const first = h.attach("first", target);
      const newest = h.attach("second", target);
      const other = h.attach("other", "tcp://127.0.0.1:3101");
      await h.idle();
      assert.strictEqual(h.service.getStructuredTextSession(), other);
      assert.strictEqual(h.service.getAttachedSession(target), newest);
      h.end(newest);
      await h.idle();
      assert.strictEqual(h.service.getAttachedSession(target), first);
      h.end(first);
      await h.idle();
      assert.strictEqual(h.service.getAttachedSession(target), undefined, "never substitute the focused attachment");
    } finally { h.dispose(); }
  });

  test("the canvas is told which runtimes a debug session is attached to", async () => {
    // Specification 25 §5.2: their panels offer End Debug. Catches Debug offered again at a runtime that is debugged,
    // End Debug at one that is not, and the Simulator's launch counted as an attachment.
    const h = harness();
    try {
      h.start("simulator");
      const packing = h.attach("packing", "tcp://127.0.0.1:3100");
      const filling = h.attach("filling", "tcp://127.0.0.1:3101");
      await h.idle();
      assert.deepStrictEqual([...h.service.attachedEndpoints()].sort(), ["tcp://127.0.0.1:3100", "tcp://127.0.0.1:3101"]);
      h.end(packing);
      await h.idle();
      assert.deepStrictEqual([...h.service.attachedEndpoints()], ["tcp://127.0.0.1:3101"]);
      h.end(filling);
      await h.idle();
      assert.deepStrictEqual([...h.service.attachedEndpoints()], []);
    } finally { h.dispose(); }
  });

  test("a launch before the language server is ready survives two unavailable replies", async () => {
    const h = harness(2);
    try {
      const session = h.start("early-launch");
      await h.idle();
      assert.strictEqual(h.service.getSimulatorSession(), undefined, "no ownership before the Rust answer");
      const until = Date.now() + 6_000;
      while (!h.service.getSimulatorSession() && Date.now() < until) {
        await new Promise((resolve) => setTimeout(resolve, 50));
      }
      assert.strictEqual(h.service.getSimulatorSession(), session, "the original notification was delivered");
      h.end(session);
      await h.idle();
      assert.strictEqual(h.service.getSimulatorSession(), undefined, "termination still follows the launch");
    } finally { h.dispose(); }
  });

  test("Simulator Stop waits for its own launch even when VS Code cancels the command and another session ends", async () => {
    const h = harness();
    try {
      const launch = h.start("simulator");
      const other = h.start("another-launch");
      const attached = h.start("attached", "attach");
      await h.idle();
      assert.strictEqual(h.service.getSimulatorSession(), launch);
      const stopped: unknown[] = [];
      let dispatched!: () => void;
      const received = new Promise<void>((resolve) => { dispatched = resolve; });
      h.debug.stopDebugging = async (session: unknown) => {
        stopped.push(session);
        h.end(other);
        dispatched();
        throw new vscode.CancellationError();
      };
      let done = false;
      const stopping = h.service.stopSimulatorSession(launch.id).then((result: { ok: boolean }) => {
        done = true;
        return result;
      });
      await received;
      await h.idle();
      await new Promise((resolve) => setTimeout(resolve, 150));
      assert.deepStrictEqual(stopped, [launch], "never stop the focused attachment");
      assert.strictEqual(done, false, "an unrelated termination cannot acknowledge Stop");
      h.end(launch);
      assert.ok((await stopping).ok);
      assert.strictEqual(h.service.getSimulatorSession(), undefined);
      assert.strictEqual(h.service.getStructuredTextSession(), attached);
      assert.ok((await h.service.stopSimulatorSession(launch.id)).ok, "repeated Stop is idempotent");
      assert.deepStrictEqual(stopped, [launch]);
    } finally { h.dispose(); }
  });

  test("a rapid Stop and relaunch do not let an old Start or Stop take over the new session", async () => {
    const h = harness();
    try {
      h.service.setRuntimeMode = async () => {};
      let launched!: ReturnType<typeof h.start>;
      let launchedEvent!: () => void;
      const started = new Promise<void>((resolve) => { launchedEvent = resolve; });
      h.commands.set("trust-lsp.debug.start", async (_program, marker) => {
        h.start("unrelated");
        launched = h.start("first", "launch", marker);
        launchedEvent();
        return true;
      });
      const stopped: unknown[] = [];
      let endedEvent!: () => void;
      const ended = new Promise<void>((resolve) => { endedEvent = resolve; });
      h.debug.stopDebugging = (session: typeof launched) => {
        stopped.push(session);
        h.end(session);
        endedEvent();
        return new Promise<void>(() => {}); // The event arrives before the command resolves.
      };
      const starting = h.service.startLocalSimulator();
      await started;
      await h.idle();
      assert.strictEqual(h.service.getSimulatorSession(), launched);
      const stopping = h.service.stopSimulatorSession(launched.id);
      await ended;
      const next = h.start("second");
      await h.idle();
      assert.ok((await stopping).ok);
      assert.ok(!(await starting).ok, "a stopped launch must not claim Start succeeded");
      assert.strictEqual(h.service.lifecycleFailure(), undefined, "a stale Start cannot overwrite the relaunch");
      assert.ok(!(await h.service.stopSimulatorSession(launched.id)).ok);
      assert.strictEqual(h.service.getSimulatorSession(), next);
      assert.deepStrictEqual(stopped, [launched], "a stale Stop must not act on the replacement");
    } finally { h.dispose(); }
  });

  test("target selection never substitutes the focused session for an empty or stale id", async () => {
    const h = harness();
    try {
      const previous = h.start("previous", "attach");
      const focused = h.start("other", "attach");
      const stopped: unknown[] = [];
      h.debug.stopDebugging = async (session: typeof previous) => {
        stopped.push(session);
        h.end(session);
      };
      assert.ok(!(await h.service.stopSessionById("")).ok);
      assert.ok((await h.service.stopSessionById(previous.id)).ok);
      assert.ok(!(await h.service.stopSessionById(previous.id)).ok);
      assert.strictEqual(h.service.getStructuredTextSession(), focused);
      assert.deepStrictEqual(stopped, [previous]);
    } finally { h.dispose(); }
  });

  test("ignores delayed lower scans without replacing a newer same-session snapshot", () => {
    const h = harness();
    try {
      const session = h.start("runtime-a");
      let changes = 0; h.service.onDidIoStateChange(() => changes++);
      h.send(session, 337); const current = h.service.lastIoState;
      assert.strictEqual(current.scan, 337);
      h.send(session, 336);
      assert.strictEqual(h.service.lastIoState, current, "delayed I/O must not replace the newer values or refresh their identity");
      assert.strictEqual(changes, 1, "an ignored delayed event must not publish another observation");
      h.send(session, 338); assert.strictEqual(h.service.lastIoState.scan, 338);
    } finally { h.dispose(); }
  });

  test("keeps I/O with its tracked session and accepts a lower scan in a new session", () => {
    const h = harness();
    try {
      const first = h.start("runtime-a"); h.send(first, 337);
      h.send({ id: "foreign", type: first.type }, 999);
      assert.strictEqual(h.service.lastIoState.scan, 337, "an untracked session must not supply active I/O");
      const next = h.start("runtime-b");
      assert.strictEqual(h.service.lastIoState.scan, undefined, "new runtime has no old-runtime scan");
      h.send(next, 1); assert.strictEqual(h.service.lastIoState.scan, 1);
      h.send(first, 338); assert.strictEqual(h.service.lastIoState.scan, 1, "old session cannot replace the active runtime");
    } finally { h.dispose(); }
  });
});
