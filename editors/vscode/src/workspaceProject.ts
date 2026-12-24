import * as vscode from "vscode";

import { projectRequest } from "./projectRequest";

export interface WorkspaceProjectState {
  readonly kind: "none" | "nonTrust" | "trust" | "malformed";
  readonly folder?: vscode.WorkspaceFolder;
  readonly issue?: string;
}

/** The manifest of a truST project in this window, whether or not it can be read: that of an open folder itself before
 * one below it, such as that of a runtime of this computer, which has a project of its own there. */
export async function findProjectManifest(): Promise<vscode.Uri | undefined> {
  const found = async (pattern: vscode.GlobPattern): Promise<vscode.Uri | undefined> =>
    (await vscode.workspace.findFiles(pattern, "**/node_modules/**", 1))[0];
  for (const folder of vscode.workspace.workspaceFolders ?? []) {
    const own = await found(new vscode.RelativePattern(folder, "trust-lsp.toml"));
    if (own) return own;
  }
  return found("**/trust-lsp.toml");
}

// "Project open" = a workspace folder is open AND it has a readable truST project manifest. Keep
// "no folder", "non-truST folder", and "malformed manifest" distinct so UI surfaces can explain
// exactly what happened instead of showing Run/Start for a project that cannot load. Whether the
// manifest can be read is the language server's answer (`trust-lsp.manifestCheck`, specification 25
// §6.2); the first check waits a bounded time for the server to start, and a server that never starts
// leaves the manifest counted as readable.
export async function getWorkspaceProjectState(): Promise<WorkspaceProjectState> {
  const folder = vscode.workspace.workspaceFolders?.[0];
  if (!folder) {
    return { kind: "none" };
  }
  const manifest = await findProjectManifest();
  if (manifest === undefined) {
    return { kind: "nonTrust", folder };
  }
  let text: string;
  try {
    const bytes = await vscode.workspace.fs.readFile(manifest);
    text = Buffer.from(bytes).toString("utf8");
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    return { kind: "malformed", folder, issue: message };
  }
  const answer = await projectRequest<{ issue: string | null }>(
    "trust-lsp.manifestCheck",
    { text }
  );
  if (answer.ok && answer.issue) {
    return { kind: "malformed", folder, issue: answer.issue };
  }
  return { kind: "trust", folder };
}

export async function workspaceHasReadableTrustProject(): Promise<boolean> {
  return (await getWorkspaceProjectState()).kind === "trust";
}
