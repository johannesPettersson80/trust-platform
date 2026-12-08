import * as vscode from "vscode";

import { prepareLessonProjectHandoff, prepareStarterProjectHandoff } from "../projectLanding";
import { openCreatedProjectFolder, openExistingProjectFolder } from "../projectOpening";
import { projectRequest } from "../projectRequest";
import { copyExample } from "./copy";
import type { ExampleEntry } from "./model";

const COPY_TO_FOLDER = "Copy to folder…";

/**
 * Opens `entry` in one click (specification 25 §3.1). The language server answers the entry's own copy in the
 * examples folder, which it copies the first time; the window then opens that copy on the lesson's README or the
 * example's program. `beforeOpen` runs once the copy is there, before the window opens it.
 */
export async function openExample(
  context: vscode.ExtensionContext,
  entry: ExampleEntry,
  beforeOpen: () => Promise<void>
): Promise<boolean> {
  const answer = await projectRequest<{ folder: string; created: boolean }>("trust-lsp.copyExample", {
    action: "open",
    root: vscode.Uri.joinPath(context.extensionUri, "media", "examples").fsPath,
    id: entry.id,
    // Acceptance automation alone names the examples folder (§3.1).
    examples: process.env.TRUST_UX_EXAMPLE_HOME || undefined,
  });
  if (!answer.ok) {
    const choice = await vscode.window.showErrorMessage(`Could not open ${entry.title}: ${answer.error}`, COPY_TO_FOLDER);
    return choice === COPY_TO_FOLDER ? copyExample(context, entry) : false;
  }
  const folder = vscode.Uri.file(answer.folder);
  if (entry.lesson) {
    await prepareLessonProjectHandoff(context, folder.fsPath, vscode.Uri.joinPath(folder, "README.md").fsPath, entry.id);
  } else if (entry.program) {
    await prepareStarterProjectHandoff(context, vscode.Uri.joinPath(folder, entry.program).fsPath, folder.fsPath);
  }
  await beforeOpen();
  if (process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER === "0") {
    return true;
  }
  return answer.created ? openCreatedProjectFolder(folder) : openExistingProjectFolder(folder);
}
