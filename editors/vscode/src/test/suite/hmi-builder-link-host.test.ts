import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";

import type { DeployDeps, DeployTarget } from "../../hmiBuilder/editor/deploy";
import { fakeRuntime, type FakeRuntime } from "./fakeControlRuntime";
import { disposeFixtureProject } from "./fixtureDocuments";
import { languageServerReady, openBuilder, postedOfType, until, workspaceMemento } from "./hmiBuilderHost";

// Specification 39, §11.2 item 6: the Link section's host side. The language server makes the link, the code and
// the file's name (`trust-lsp.hmiPageLink`, whose rules are tested in Rust); these tests prove what only the editor
// does: it says which file is edited, starts the address as the selected run target's web server (the simulator has
// none), remembers a typed address for the workspace, and saves the QR code where the user chooses.

const fixtureProjects: string[] = [];

function project(): { root: string; page: string } {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "trust-hmi-link-"));
  fixtureProjects.push(root);
  fs.mkdirSync(path.join(root, "hmi", "pages"), { recursive: true });
  fs.mkdirSync(path.join(root, "src"));
  fs.writeFileSync(path.join(root, "src", "main.st"), "PROGRAM Main\nEND_PROGRAM\n");
  const page = path.join(root, "hmi", "pages", "overview.toml");
  fs.writeFileSync(page, 'format = 1\ntitle = "Overview"\n');
  return { root, page };
}

/** A runtime whose topology names its own web server on every interface, port 8080. */
function runtime(): Promise<FakeRuntime> {
  const endpoints = [{ protocol: "web", source: "self", params: { listen: "0.0.0.0:8080", tls: false } }];
  return fakeRuntime(() => ({ ok: true, result: { hosts: [{ runtimes: [{ endpoints }] }] } }));
}

function selected(control: FakeRuntime, simulator = false): DeployDeps {
  const target: DeployTarget = { endpoint: control.endpoint, token: "secret", label: "Line 1", simulator };
  return { target: async () => target };
}

const settle = (milliseconds = 300): Promise<void> => new Promise((resolve) => setTimeout(resolve, milliseconds));

suite("HMI Builder editor: the Link section's host side", function () {
  this.timeout(60000);

  suiteSetup(languageServerReady);

  teardown(async () => {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    for (const root of fixtureProjects.splice(0)) await disposeFixtureProject(root);
  });

  test("the editor says which file it edits, and without a run target a link starts with no address", async () => {
    // It catches a file named by anything but its path in the project (the language server decides by that path
    // whether the file is a page), and an address invented when no runtime is selected.
    const { page } = project();
    const { webview, panel } = await openBuilder(page, undefined, undefined, { target: async () => undefined });
    webview.send({ type: "ready" });
    await until("the link", () => postedOfType(webview, "link")[0]);
    await settle();
    assert.deepStrictEqual(postedOfType(webview, "link"), [{ type: "link", file: "hmi/pages/overview.toml" }]);
    panel.dispose();
  });

  test("the selected run target's web server is the address to start with, as its topology names it", async () => {
    // §16.2 item 8: the address comes from the runtime's own `fleet.topology`, asked with the target's token. It
    // catches an address made from the control endpoint's port, and a request made without the token.
    const { page } = project();
    const control = await runtime();
    try {
      const { webview, panel } = await openBuilder(page, undefined, undefined, selected(control));
      webview.send({ type: "ready" });
      const link = await until("the address", () => postedOfType(webview, "link").find((message) => message.address));
      assert.deepStrictEqual(link, { type: "link", file: "hmi/pages/overview.toml", address: "http://127.0.0.1:8080" });
      assert.deepStrictEqual(
        control.received.map((request) => [request.type, request.auth]),
        [["fleet.topology", "secret"]],
      );
      panel.dispose();
    } finally {
      await control.close();
    }
  });

  test("the simulator has no web server: no address is suggested and the runtime is not asked", async () => {
    // §11.2 item 6. It catches an address suggested for the simulator, whose control endpoint is no web server.
    const { page } = project();
    const control = await runtime();
    try {
      const { webview, panel } = await openBuilder(page, undefined, undefined, selected(control, true));
      webview.send({ type: "ready" });
      await until("the file", () => postedOfType(webview, "link")[0]);
      await settle();
      assert.deepStrictEqual(
        postedOfType(webview, "link").map((message) => message.address),
        [undefined],
      );
      assert.deepStrictEqual(control.received, []);
      panel.dispose();
    } finally {
      await control.close();
    }
  });

  test("a runtime that does not answer gives no address, and the editor goes on", async () => {
    // It catches an editor that fails its start, or shows an address, when the run target does not answer.
    const { page } = project();
    const control = await fakeRuntime(() => ({ ok: false, error: { code: "unavailable", message: "no topology" } }));
    try {
      const { webview, panel } = await openBuilder(page, undefined, undefined, selected(control));
      webview.send({ type: "ready" });
      await until("the page", () => postedOfType(webview, "pages")[0]);
      await until("the topology asked", () => control.received.length > 0 || undefined);
      await settle();
      assert.deepStrictEqual(
        postedOfType(webview, "link").map((message) => message.address),
        [undefined],
      );
      panel.dispose();
    } finally {
      await control.close();
    }
  });

  test("an address typed is remembered for the workspace and comes first the next time", async () => {
    // §11.2 item 6: typed until changed. It catches an address that is forgotten when the editor closes, one that
    // is remembered for every workspace, and a typed address that the run target's replaces.
    const { page } = project();
    const control = await runtime();
    const remembered = workspaceMemento();
    try {
      const first = await openBuilder(page, undefined, undefined, selected(control), undefined, remembered);
      first.webview.send({ type: "linkAddress", address: "https://panel.local:8443" });
      first.panel.dispose();
      const second = await openBuilder(page, undefined, undefined, selected(control), undefined, remembered);
      second.webview.send({ type: "ready" });
      await until("the link", () => postedOfType(second.webview, "link")[0]);
      await settle();
      assert.deepStrictEqual(postedOfType(second.webview, "link"), [
        { type: "link", file: "hmi/pages/overview.toml", address: "https://panel.local:8443" },
      ]);
      assert.deepStrictEqual(control.received, [], "the run target is not asked while an address is typed");
      const other = await openBuilder(page, undefined, undefined, { target: async () => undefined });
      other.webview.send({ type: "ready" });
      await until("the link", () => postedOfType(other.webview, "link")[0]);
      assert.deepStrictEqual(
        postedOfType(other.webview, "link").map((message) => message.address),
        [undefined],
        "another workspace has none",
      );
      second.panel.dispose();
      other.panel.dispose();
    } finally {
      await control.close();
    }
  });

  test("a section shown without an address makes the editor look for the run target's again", async () => {
    // It catches a section that stays empty when a runtime was started after the editor opened.
    const { page } = project();
    const control = await runtime();
    let running = false;
    const deploy: DeployDeps = {
      target: async () =>
        running ? { endpoint: control.endpoint, token: "secret", label: "Line 1", simulator: false } : undefined,
    };
    try {
      const { webview, panel } = await openBuilder(page, undefined, undefined, deploy);
      webview.send({ type: "ready" });
      await until("the file", () => postedOfType(webview, "link")[0]);
      await settle();
      assert.strictEqual(postedOfType(webview, "link").length, 1);
      running = true;
      webview.send({ type: "linkAsk" });
      const found = await until("the address", () => postedOfType(webview, "link").find((message) => message.address));
      assert.strictEqual(found.address, "http://127.0.0.1:8080");
      panel.dispose();
    } finally {
      await control.close();
    }
  });

  test("Save QR code asks where to save, offers the language server's file name, and writes the image there", async () => {
    // §11.2 item 6. It catches an image written without asking, one offered under another name, and a dismissed
    // dialog that still writes.
    const { root, page } = project();
    const { webview, panel } = await openBuilder(page, undefined, undefined, { target: async () => undefined });
    const chosen = path.join(root, "printed.svg");
    const offered: vscode.SaveDialogOptions[] = [];
    const original = vscode.window.showSaveDialog;
    let answer: string | undefined = chosen;
    vscode.window.showSaveDialog = (async (options?: vscode.SaveDialogOptions) => {
      offered.push(options ?? {});
      return answer ? vscode.Uri.file(answer) : undefined;
    }) as typeof vscode.window.showSaveDialog;
    try {
      const svg = '<svg xmlns="http://www.w3.org/2000/svg"><rect width="1" height="1"/></svg>';
      webview.send({ type: "saveQr", svg, fileName: "overview-link.svg" });
      await until("the file", () => (fs.existsSync(chosen) && fs.readFileSync(chosen, "utf8") === svg) || undefined);
      assert.strictEqual(offered.length, 1);
      assert.strictEqual(offered[0].defaultUri?.fsPath, path.join(root, "overview-link.svg"));
      assert.deepStrictEqual(offered[0].filters, { "SVG image": ["svg"] });
      answer = undefined;
      webview.send({ type: "saveQr", svg, fileName: "overview-link.svg" });
      await until("the second dialog", () => (offered.length === 2 ? true : undefined));
      await settle();
      assert.ok(!fs.existsSync(path.join(root, "overview-link.svg")), "a dismissed dialog writes nothing");
    } finally {
      vscode.window.showSaveDialog = original;
      panel.dispose();
    }
  });
});
