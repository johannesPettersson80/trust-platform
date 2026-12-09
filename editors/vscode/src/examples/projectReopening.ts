import * as vscode from "vscode";

import { openExistingProjectFolder } from "../projectOpening";
import type { LessonCopy } from "./load";

export type RetainedProjectReopenResult =
  | { readonly kind: "opened"; readonly projectPath: string }
  | { readonly kind: "missing"; readonly projectPath: string }
  | { readonly kind: "cancelled" };

/**
 * Open existing project of a lesson (specification 25 §11.6): a QuickPick of the exact folders of the lesson's copies
 * that Copy to folder… made, as the language server answered them. A copy whose folder the language server found
 * missing is reported for recovery, never opened or made again.
 */
export async function openRetainedControlLessonProject(
  copies: ReadonlyArray<LessonCopy>,
  choose: (paths: ReadonlyArray<string>) => Promise<string | undefined> = async (paths) =>
    vscode.window.showQuickPick(paths, { placeHolder: "Choose a saved lesson project" }),
  open: (projectPath: string) => Promise<boolean> = (projectPath) => openExistingProjectFolder(vscode.Uri.file(projectPath)),
): Promise<RetainedProjectReopenResult> {
  const selected = await choose(copies.map((copy) => copy.folder));
  const copy = copies.find((candidate) => candidate.folder === selected);
  if (!copy) return { kind: "cancelled" };
  if (!copy.present) return { kind: "missing", projectPath: copy.folder };
  return (await open(copy.folder))
    ? { kind: "opened", projectPath: copy.folder }
    : { kind: "cancelled" };
}
