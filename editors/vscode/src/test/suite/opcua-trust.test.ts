import * as assert from "assert";
import * as fs from "fs/promises";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import { languageServerReady } from "./hmiBuilderHost";

type WindowLike = Record<string, unknown>;

/** Adds `root` to the workspace's folders, or removes it, and waits until VS Code has. */
async function workspaceFolder(root: vscode.Uri, add: boolean): Promise<void> {
  const current = vscode.workspace.workspaceFolders ?? [];
  const index = add ? current.length : current.findIndex((item) => item.uri.toString() === root.toString());
  if (index < 0) return;
  await new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => {
      change.dispose();
      reject(new Error("workspace change timed out"));
    }, 10000);
    const change = vscode.workspace.onDidChangeWorkspaceFolders(() => {
      clearTimeout(timer);
      change.dispose();
      resolve();
    });
    if (!vscode.workspace.updateWorkspaceFolders(index, add ? 0 : 1, ...(add ? [{ uri: root }] : []))) {
      clearTimeout(timer);
      change.dispose();
      reject(new Error("workspace change refused"));
    }
  });
}

// Specification 11, "OPC UA client configuration, trust, and one-shot operation integrity": the OPC UA client's
// certificate store of a project is `security/opcua/client-connections` in the project's folder, the runtime, a
// project's `comm.test` and browsing use it, and `comm opcua-trust --project` lists and clears its trusted server
// certificates. Clear Trusted OPC UA Server Certificates acts on the store of the active file's runtime project.
// Catches a command that clears another store, the temporary folder's, and leaves the trust that the runtime
// keeps in place.
suite("OPC UA trusted server certificates (VS Code)", function () {
  this.timeout(60000);

  test("Clear removes the trusted server certificates of the active file's runtime project", async () => {
    await vscode.extensions.getExtension("trust-platform.trust-lsp")?.activate();
    await languageServerReady();
    const root = vscode.Uri.file(await fs.mkdtemp(path.join(os.tmpdir(), "trust-opcua-trust-")));
    const store = path.join(root.fsPath, "security", "opcua", "client-connections");
    const certificate = path.join(store, "trusted", "server.der");
    await fs.mkdir(path.join(root.fsPath, "src"), { recursive: true });
    await fs.mkdir(path.dirname(certificate), { recursive: true });
    await fs.writeFile(path.join(root.fsPath, "runtime.toml"), "[bundle]\nversion = 1\n");
    await fs.writeFile(path.join(root.fsPath, "src", "Main.st"), "PROGRAM Main\nEND_PROGRAM\n");
    await fs.writeFile(certificate, "a trusted server certificate");

    const windowLike = vscode.window as unknown as WindowLike;
    const originalWarning = windowLike.showWarningMessage;
    const originalInformation = windowLike.showInformationMessage;
    const warnings: unknown[][] = [];
    const informations: unknown[][] = [];
    await workspaceFolder(root, true);
    try {
      await vscode.window.showTextDocument(vscode.Uri.joinPath(root, "src", "Main.st"));
      windowLike.showWarningMessage = async (...args: unknown[]) => {
        warnings.push(args);
        return "Clear";
      };
      windowLike.showInformationMessage = async (...args: unknown[]) => {
        informations.push(args);
        return undefined;
      };
      await vscode.commands.executeCommand("trust-lsp.opcua.clearTrustedCertificates");
    } finally {
      windowLike.showWarningMessage = originalWarning;
      windowLike.showInformationMessage = originalInformation;
      await vscode.commands.executeCommand("workbench.action.closeAllEditors");
      await workspaceFolder(root, false);
    }

    try {
      assert.strictEqual(warnings.length, 1, `one confirmation: ${JSON.stringify(warnings)}`);
      assert.strictEqual(
        warnings[0][0],
        `Clear 1 trusted OPC UA server certificate(s) in ${store}? truST will require explicit trust again the next time it connects.`
      );
      assert.deepStrictEqual(
        informations.map((call) => call[0]),
        ["Cleared 1 trusted OPC UA server certificate(s)."]
      );
      await assert.rejects(fs.stat(certificate), "the project's trusted certificate is removed");
    } finally {
      await fs.rm(root.fsPath, { recursive: true, force: true });
    }
  });
});
