import * as assert from "assert";
import * as vscode from "vscode";

import type { ProjectAnswer } from "../../projectRequest";
import { frameTracker, RunningValues, type RunningValuesAnswer, type RunningValuesStatus } from "../../runningValues";
import { activateLifecycle, harness as lifecycleHarness } from "./runtime-lifecycle-observation.test";

// Running decorations (specification 14 §7.1.3) follow the visible source while its PLC runs.
// They yield to the debugger's frame at a stop and discard late reads across lifecycle events.

const CONNECTED: RunningValuesStatus = {
  runtimeMode: "online",
  endpoint: "tcp://10.0.0.5:4840",
  projectEndpoint: "",
  windowConnection: true,
  inlineValuesEnabled: true,
};

const SOURCE = "PROGRAM Main\nVAR\n    Running : BOOL;\nEND_VAR\nRunning := NOT Running;\nEND_PROGRAM\n";

const ANSWER: RunningValuesAnswer = {
  connected: true,
  values: [{ range: { start: { line: 4, character: 0 }, end: { line: 4, character: 7 } }, text: " = TRUE" }],
};

function wait(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/** Running values whose requests answer when the test lets them, recording what they asked and drew. */
function harness() {
  const asked: object[] = [];
  const drawn: Array<{ editor: vscode.TextEditor; values: vscode.DecorationOptions[] }> = [];
  const pending: Array<() => void> = [];
  const running = new RunningValues(
    (argument) => {
      asked.push(argument);
      return new Promise<ProjectAnswer<RunningValuesAnswer>>((resolve) =>
        pending.push(() => resolve({ ok: true, ...ANSWER }))
      );
    },
    (editor, values) => drawn.push({ editor, values }),
    5
  );
  const answer = async () => {
    const next = pending.shift();
    assert.ok(next, "a request waits for its answer");
    next();
    await wait(0);
  };
  return { running, asked, drawn, answer };
}

async function openSource(language = "structured-text"): Promise<vscode.TextEditor> {
  const document = await vscode.workspace.openTextDocument({ language, content: SOURCE });
  return vscode.window.showTextDocument(document);
}

suite("Running values", () => {
  // Catches values asked for other lines or another target, and texts drawn elsewhere than the answer names.
  test("asks for the visible lines of the active source and draws each answer after its variable", async () => {
    const editor = await openSource();
    const { running, asked, drawn, answer } = harness();
    running.follow(CONNECTED, editor, false);
    await wait(20);
    await answer();
    running.stop();
    assert.deepStrictEqual(asked[0], {
      action: "runningValues",
      uri: editor.document.uri.toString(),
      range: { start: { line: 0, character: 0 }, end: { line: 6, character: 0 } },
      runtimeMode: "online",
      endpoint: "tcp://10.0.0.5:4840",
      projectEndpoint: "",
    });
    assert.strictEqual(drawn[0].editor, editor);
    assert.strictEqual(drawn[0].values.length, 1);
    assert.ok(drawn[0].values[0].range.isEqual(new vscode.Range(4, 0, 4, 7)));
    assert.strictEqual(drawn[0].values[0].renderOptions?.after?.contentText, " = TRUE");
    assert.deepStrictEqual(drawn[drawn.length - 1].values, [], "a stop clears what was drawn");
  });

  // Catches a request while the debugger frame owns the inline values or no connection exists.
  test("asks nothing while paused, without the connection, with inline values off or for another language", async () => {
    const source = await openSource();
    const text = await openSource("plaintext");
    const { running, asked } = harness();
    running.follow(CONNECTED, source, true);
    running.follow({ ...CONNECTED, windowConnection: false }, source, false);
    running.follow({ ...CONNECTED, inlineValuesEnabled: false }, source, false);
    running.follow(CONNECTED, text, false);
    running.follow(CONNECTED, undefined, false);
    await wait(20);
    assert.deepStrictEqual(asked, []);
  });

  // Catches values drawn at the places they had before an edit: an answer to the text before the edit is not drawn,
  // and an edit clears what was drawn until the next read.
  test("an edit clears the values, and an answer to the text before it is not drawn", async () => {
    const editor = await openSource();
    const { running, drawn, answer } = harness();
    running.follow(CONNECTED, editor, false);
    await wait(20);
    await answer();
    assert.strictEqual(drawn.length, 1);
    await wait(20);
    await editor.edit((edit) => edit.insert(new vscode.Position(4, 0), "  "));
    running.changed(editor.document);
    assert.deepStrictEqual(drawn[drawn.length - 1].values, [], "the edit clears the values");
    const drawnBefore = drawn.length;
    await answer();
    assert.strictEqual(drawn.length, drawnBefore, "the answer to the text before the edit is not drawn");
    running.stop();
  });

  test("a running launch is monitored and a paused frame suppresses late replies until Continue", async () => {
    const source = await openSource();
    const { running, asked, drawn, answer } = harness();
    const controller = {
      owner: "simulator" as const,
      process: "running",
      expected: { state: "running", held: false },
      simulatorSessionId: "launch-2",
      session: { id: "launch-2", request: "launch", controlEndpoint: "tcp://127.0.0.1:3100" },
    };
    const status = { runtimeMode: "simulate", endpoint: "", controller };
    const tracker = frameTracker((held) => running.follow(status, source, held));
    try {
      running.follow(status, source, false);
      await wait(20);
      assert.deepStrictEqual((asked[0] as { controller: object }).controller, controller);
      await answer();
      assert.strictEqual(drawn[0].values.length, 1);
      await wait(20);
      tracker.onDidSendMessage?.({ type: "event", event: "stopped", body: { reason: "breakpoint" } });
      assert.deepStrictEqual(drawn[1].values, [], "the paused frame owns inline values");
      await answer();
      tracker.onDidSendMessage?.({ type: "response", command: "continue", success: false });
      await wait(20);
      assert.strictEqual(drawn.length, 2, "a late answer cannot paint over a breakpoint");
      assert.strictEqual(asked.length, 2, "nothing is read while stopped");
      tracker.onDidSendMessage?.({ type: "response", command: "continue", success: true });
      await wait(20);
      await answer();
      assert.strictEqual(drawn[2].values.length, 1, "Continue resumes monitoring");
    } finally {
      running.stop();
    }
  });

  test("Live Values focus keeps the visible source, closing or replacing it drops pending draws", async () => {
    const other = await openSource("plaintext");
    const source = await openSource();
    const { running, drawn, answer } = harness();
    try {
      running.followVisible(CONNECTED, source, [source], false);
      await wait(20);
      running.followVisible(CONNECTED, undefined, [source], false);
      await answer();
      assert.strictEqual(drawn[0].editor, source);
      assert.strictEqual(drawn[0].values.length, 1);
      await wait(20);
      running.followVisible(CONNECTED, undefined, [], false);
      assert.deepStrictEqual(drawn[1].values, [], "closing the visible file clears its decorations");
      running.followVisible(CONNECTED, source, [source], false);
      await answer();
      assert.strictEqual(drawn.length, 2, "the previous view must not paint after reopening");
      await wait(20);
      running.followVisible(CONNECTED, other, [source, other], false);
      await answer();
      assert.strictEqual(drawn.length, 2, "an unrelated editor must not inherit running values");
    } finally {
      running.stop();
    }
  });

  test("persisting the same selection drops old draws and resumes without another controller event", async () => {
    const source = await openSource();
    const { running, asked, drawn, answer } = harness();
    const changed = new vscode.EventEmitter<void>();
    let selected: RunningValuesStatus | undefined = CONNECTED;
    const follow = () => running.follow(selected, source, false);
    const watch = running.watchSelection(changed.event, follow);
    try {
      follow();
      await wait(20);
      await answer();
      await wait(20);
      changed.fire();
      assert.deepStrictEqual(drawn[1].values, [], "the notification clears old annotations immediately");
      await answer();
      assert.strictEqual(drawn.length, 2, "the invalidated answer was dropped");
      await wait(20);
      await answer();
      assert.strictEqual(drawn[2].values.length, 1, "the same view resumed monitoring");
      selected = undefined;
      changed.fire();
      const stopped = asked.length;
      await wait(20);
      assert.strictEqual(asked.length, stopped, "a different target waits for its own controller view");
    } finally {
      watch.dispose();
      changed.dispose();
      running.stop();
    }
  });

  for (const owner of ["session", "managed"] as const) {
    test(`a ${owner} controller follows only its own debugger hold and replacement`, async function () {
      this.timeout(30_000);
      await activateLifecycle();
      const source = await openSource();
      const h = lifecycleHarness();
      const { running, asked, drawn, answer } = harness();
      const status = {
        ...CONNECTED,
        controller: { owner, endpoint: CONNECTED.endpoint, process: "running", expected: { state: "running", held: false } },
      };
      const paused = new Set<string>();
      const follow = () => running.followController(status, paused, h.service);
      const askedSession = () => (asked[asked.length - 1] as RunningValuesStatus).controller?.session?.id;
      const subscription = h.service.onDidChange(follow);
      try {
        const other = h.attach("other", "tcp://10.0.0.6:4840");
        paused.add(other.id);
        await h.idle();
        await wait(20);
        assert.strictEqual(askedSession(), undefined, "a different attachment cannot supply this read");
        await answer();
        assert.strictEqual(drawn[0].editor, source);
        assert.strictEqual(drawn[0].values.length, 1, "an unrelated pause must not hide values");
        await wait(20);
        const selected = h.attach("selected", CONNECTED.endpoint);
        const launch = h.start("unrelated-launch");
        paused.add(launch.id);
        await h.idle();
        assert.strictEqual(h.service.getStructuredTextSession(), launch);
        await answer();
        assert.strictEqual(drawn[drawn.length - 1].values.length, 0, "discard the earlier pending reply");
        await wait(20);
        assert.strictEqual(askedSession(), selected.id, "the selected attachment owns the read");
        await answer();
        assert.strictEqual(drawn[drawn.length - 1].values.length, 1);
        paused.add(selected.id);
        follow();
        assert.strictEqual(drawn[drawn.length - 1].values.length, 0, "the selected paused frame takes over");
        const reads = asked.length;
        await wait(20);
        assert.strictEqual(asked.length, reads);
      } finally {
        subscription.dispose();
        running.stop();
        h.dispose();
      }
    });
  }

  test("replacing the attached session on the same endpoint invalidates its outstanding answer", async () => {
    const source = await openSource();
    const { running, drawn, answer } = harness();
    const attached = (id: string): RunningValuesStatus => ({
      ...CONNECTED,
      windowConnection: false,
      controller: {
        owner: "session",
        endpoint: CONNECTED.endpoint,
        expected: { connected: true, state: "running", held: false, runtimeId: "line-3" },
        session: { id, request: "attach", endpoint: CONNECTED.endpoint },
      },
    });
    try {
      running.follow(attached("first"), source, false);
      await wait(20);
      running.follow(attached("second"), source, false);
      await wait(20);
      await answer();
      assert.strictEqual(drawn.length, 0, "an old session must not paint over a newer one");
      await answer();
      assert.strictEqual(drawn.length, 1);
      assert.strictEqual(drawn[0].values.length, 1, "a running attach still shows values");
    } finally {
      running.stop();
    }
  });
});
