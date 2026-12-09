import * as vscode from "vscode";

import { prepareLessonProjectHandoff, prepareStarterProjectHandoff } from "../projectLanding";
import { openPendingProjectLanding } from "../projectLandingActivation";
import { openCreatedProjectFolder } from "../projectOpening";
export { OPEN_LESSON_README_KEY } from "../projectLanding";
import type { ExampleEntry } from "./model";
import { adaptCopiedLessonReadme } from "./copiedLessonReadme";
import { galleryRoot } from "./load";
import { projectRequest } from "../projectRequest";

// Copy the selected example, then hand its intended destination to the shared
// activation dispatcher before opening the new folder.
export async function copyExample(
  context: vscode.ExtensionContext,
  entry: ExampleEntry
): Promise<boolean> {
  const automation = await readAcceptanceCopyOverride(entry);
  const base = automation?.base ?? (await promptExampleDestination());
  if (!base) {
    return false;
  }

  const source = vscode.Uri.joinPath(
    context.extensionUri,
    "media",
    "examples",
    entry.path
  );
  while (true) {
    const name = automation?.name ?? (await promptExampleName(entry));
    if (!name) {
      return false;
    }
    const nameValidation = await validateExampleFolderName(name);
    if (nameValidation) {
      void vscode.window.showErrorMessage(nameValidation);
      return false;
    }
    const dest = vscode.Uri.joinPath(base, name.trim());
    if (await pathExists(dest)) {
      if (automation) {
        return false;
      }
      const choice = await vscode.window.showWarningMessage(
        `${dest.fsPath} already exists. Choose another project name; existing files will not be overwritten.`,
        { modal: true },
        "Choose another name"
      );
      if (choice === "Choose another name") {
        continue;
      }
      return false;
    }

    try {
      await vscode.workspace.fs.copy(source, dest, { overwrite: false });
      if (entry.lesson) {
        await adaptCopiedLessonReadme(context, entry, dest);
      }
    } catch (error) {
      void vscode.window.showErrorMessage(
        `Could not copy the example: ${String(error)}`
      );
      return false;
    }

    if (entry.lesson) {
      await retainLessonCopy(context, entry, dest);
    }

    // Keep one landing handoff per copied project. Control lessons land on their
    // instructions; ordinary starters land on their program, which the language server
    // names (src/Main.st, or src/lib.rs of a Rust-first project). Setting both keys
    // caused two activation consumers to compete for the first editor.
    if (entry.lesson) {
      await prepareLessonProjectHandoff(
        context,
        dest.fsPath,
        vscode.Uri.joinPath(dest, "README.md").fsPath,
        entry.id
      );
    } else if (entry.program) {
      await prepareStarterProjectHandoff(context, vscode.Uri.joinPath(dest, entry.program).fsPath, dest.fsPath);
    }
    if (automation?.openFolder === false) {
      return true;
    }
    return openCreatedProjectFolder(dest);
  }
}

/**
 * Has the language server record the complete copy of a lesson, before the window opens it (specification 25 §3.1):
 * a value written to `globalState` just before the reload can be lost, the record cannot (§11.6). A record that cannot
 * be written is reported in a dialog that the learner closes before the window opens the copy, because opening the copy
 * reloads the window, which would close a notification unread.
 */
async function retainLessonCopy(context: vscode.ExtensionContext, entry: ExampleEntry, dest: vscode.Uri): Promise<void> {
  const answer = await projectRequest<{ recorded: boolean }>("trust-lsp.copyExample", {
    action: "retain",
    root: galleryRoot(context),
    id: entry.id,
    folder: dest.fsPath,
    store: context.globalStorageUri.fsPath,
  });
  if (!answer.ok) {
    await vscode.window.showWarningMessage(
      `The lesson is copied to ${dest.fsPath}, but the gallery could not record the copy for your progress: ${answer.error}`,
      { modal: true }
    );
  }
}

/**
 * Compatibility entrypoint for the shared project landing dispatcher. Missing
 * destinations produce recovery guidance; unrelated workspaces leave them pending.
 */
export async function openPendingControlLessonReadme(
  context: vscode.ExtensionContext
): Promise<void> {
  await openPendingProjectLanding(context);
}

async function promptExampleDestination(): Promise<vscode.Uri | undefined> {
  const selection = await vscode.window.showOpenDialog({
    canSelectFiles: false,
    canSelectFolders: true,
    canSelectMany: false,
    openLabel: "Select destination folder",
  });
  return selection?.[0];
}

async function promptExampleName(entry: ExampleEntry): Promise<string | undefined> {
  return vscode.window.showInputBox({
    prompt: "New project folder name",
    value: entry.id,
    validateInput: validateExampleFolderName,
  });
}

/**
 * Why `value` is not a folder name the copy can take, or undefined: the language server's rule of a project name
 * (`trust-lsp.copyExample`, specification 25 §3.1).
 */
export async function validateExampleFolderName(value: string): Promise<string | undefined> {
  const answer = await projectRequest<{ problem: string | null }>("trust-lsp.copyExample", {
    action: "name",
    name: value,
  });
  if (!answer.ok) {
    return answer.error;
  }
  return answer.problem ?? undefined;
}

async function readAcceptanceCopyOverride(
  entry: ExampleEntry
): Promise<{ base: vscode.Uri; name: string; openFolder: boolean } | undefined> {
  const base = process.env.TRUST_UX_EXAMPLE_DESTINATION;
  if (!base) {
    return undefined;
  }
  const name = (process.env.TRUST_UX_EXAMPLE_NAME || entry.id).trim();
  const validation = await validateExampleFolderName(name);
  if (validation) {
    throw new Error(`Invalid TRUST_UX_EXAMPLE_NAME: ${validation}`);
  }
  return {
    base: vscode.Uri.file(base),
    name,
    openFolder: process.env.TRUST_UX_EXAMPLE_OPEN_FOLDER !== "0",
  };
}

async function pathExists(uri: vscode.Uri): Promise<boolean> {
  try {
    await vscode.workspace.fs.stat(uri);
    return true;
  } catch {
    return false;
  }
}
