import * as vscode from "vscode";

import { prepareLessonProjectHandoff, prepareStarterProjectHandoff } from "../projectLanding";
import { openPendingProjectLanding } from "../projectLandingActivation";
import { openCreatedProjectFolder, openExistingProjectFolder } from "../projectOpening";
import { projectRequest } from "../projectRequest";
import type { ExampleEntry } from "./model";

const COPY_TO_FOLDER = "Copy to folder…";

/** The language server's answer to an Open: the copy, whether this Open made it, and the file to land on. */
interface OpenAnswer {
  readonly folder: string;
  readonly created: boolean;
  readonly landing: { readonly kind: "lesson" | "starter"; readonly file: string } | null;
}

/**
 * Opens `entry` in one click (specification 25 §3.1). The language server answers the entry's own copy in the
 * examples folder, which it copies the first time, and the file to land on; the window then opens that copy and
 * lands on the file. A refusal shows its reason and offers Copy to folder…: `copy` when the learner takes it.
 */
export async function openExample(
  context: vscode.ExtensionContext,
  entry: ExampleEntry
): Promise<"opened" | "copy" | "not opened"> {
  const answer = await projectRequest<OpenAnswer>("trust-lsp.copyExample", {
    action: "open",
    root: vscode.Uri.joinPath(context.extensionUri, "media", "examples").fsPath,
    id: entry.id,
    // Acceptance automation alone names the examples folder (§3.1).
    examples: process.env.TRUST_UX_EXAMPLE_HOME || undefined,
  });
  if (!answer.ok) {
    const choice = await vscode.window.showErrorMessage(`Could not open ${entry.title}: ${answer.error}`, COPY_TO_FOLDER);
    return choice === COPY_TO_FOLDER ? "copy" : "not opened";
  }
  const folder = vscode.Uri.file(answer.folder);
  if (answer.landing?.kind === "lesson") {
    await prepareLessonProjectHandoff(context, answer.folder, answer.landing.file, entry.id);
  } else if (answer.landing) {
    await prepareStarterProjectHandoff(context, answer.landing.file, answer.folder);
  }
  if (process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER === "0") {
    return "opened";
  }
  // VS Code only focuses a window that already shows the folder, so a copy that is this window's folder lands here.
  if (vscode.workspace.getWorkspaceFolder(folder)?.uri.toString() === folder.toString()) {
    await openPendingProjectLanding(context);
    return "opened";
  }
  const opened = answer.created ? await openCreatedProjectFolder(folder) : await openExistingProjectFolder(folder);
  return opened ? "opened" : "not opened";
}
