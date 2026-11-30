import * as assert from "assert";
import * as vscode from "vscode";

import { closeWorkbench, remember, type Closable } from "../../acceptance/suite/teardown";

/** A DevTools connection that records what the teardown asks of it; `detach` decides how its detach answers. */
function recorded(calls: string[], name: string, detach: () => Promise<unknown> = async () => ({})): Closable {
  return {
    send: (method, params) => {
      calls.push(`${name} ${method} ${JSON.stringify(params)}`);
      return detach();
    },
    close: () => {
      calls.push(`${name} close`);
    },
  };
}

// Specification 22, "Acceptance journeys on the packaged extension": a session ends with its editors and webviews closed
// and its DevTools sessions detached before VS Code exits (checklist W50: VS Code ended with a Chromium CHECK after the
// hmi-equipment journey had passed, its Live HMI webview open and a DevTools client attached).
suite("Acceptance session teardown (specification 22)", () => {
  test("the editors close first, then each workbench page detaches and its connection closes, once", async () => {
    // Catches a teardown that leaves an editor open, closes a connection before its page detaches, or closes a connection
    // twice when the teardown runs again.
    const document = await vscode.workspace.openTextDocument({ content: "journey" });
    await vscode.window.showTextDocument(document, { preview: false });
    const calls: string[] = [];
    remember({ connection: recorded(calls, "first"), pageSession: "page-1" });
    remember({ connection: recorded(calls, "second"), pageSession: "page-2" });

    await closeWorkbench(0);

    assert.strictEqual(vscode.window.tabGroups.all.flatMap((group) => group.tabs).length, 0, "no editor is left open");
    assert.deepStrictEqual(calls, [
      'first Target.detachFromTarget {"sessionId":"page-1"}',
      "first close",
      'second Target.detachFromTarget {"sessionId":"page-2"}',
      "second close",
    ]);
    await closeWorkbench(0);
    assert.strictEqual(calls.length, 4, "a closed connection is not closed again");
  });

  test("a page that does not detach still has its connection closed, and the teardown does not fail", async () => {
    // Catches a refused detach (the renderer already gone) that would skip the close or fail the journey's result.
    const calls: string[] = [];
    remember({ connection: recorded(calls, "gone", () => Promise.reject(new Error("No target with given id found"))), pageSession: "page-3" });

    await closeWorkbench(0);

    assert.deepStrictEqual(calls, ['gone Target.detachFromTarget {"sessionId":"page-3"}', "gone close"]);
  });
});
