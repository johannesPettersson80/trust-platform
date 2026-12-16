import * as assert from "assert";
import * as vscode from "vscode";

import type { ProjectAnswer } from "../../projectRequest";
import { RunningValues, type RunningValuesAnswer, type RunningValuesStatus } from "../../runningValues";

// Running values in the editor (specification 14 §7.1.3): while the window is connected and no debug session runs, the
// active Structured Text editor asks the language server for its visible lines at Live Values' pace and draws each
// answered text after its variable; it asks nothing otherwise, and clears what it drew when it stops or the text changes.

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

  // Catches values read during a debug session, whose inline values are the stopped frame's, or without Connect.
  test("asks nothing while debugging, without the connection, with inline values off or for another language", async () => {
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
});
