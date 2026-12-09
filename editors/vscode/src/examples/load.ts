import * as vscode from "vscode";

import { projectRequest } from "../projectRequest";
import type {
  ControlLesson,
  ControlLessonAvailability,
  ControlLessonMetadata,
  ControlLessonSummary,
} from "./controlLesson";
import type { ExampleEntry } from "./model";

// The gallery's entries come from the language server (`trust-lsp.examplesCatalog`, specification 25 §3.1): it reads
// the packaged manifest and every lesson's lesson.json, decides each lesson's availability and which entries can be
// copied, which copies of each lesson Copy to folder… made, from its record in the extension's storage (§11.6), and
// which lesson ids the learner's progress holds. This module asks and maps the answer.

/** The lesson ids that an earlier version kept in `globalState` as the learner's progress; still read (§11.6). */
const COMPLETED_CONTROL_LESSONS_KEY = "trust.examples.completedControlLessons";
/** The Copy to folder… copies that an earlier version kept in `globalState`; still read (§11.6). */
const CONTROL_LESSON_PROJECTS_KEY = "trust.examples.controlLessonProjects";

interface CatalogEntry {
  readonly id: string;
  readonly title: string;
  readonly description: string;
  readonly path: string;
  readonly program: string;
  readonly hardware: string;
  readonly tags?: ReadonlyArray<string>;
  readonly lesson?: ControlLessonMetadata;
  readonly lessonAvailability?: { readonly kind: "available" } | { readonly kind: "unavailable"; readonly reason: string };
  readonly copyable: boolean;
  readonly execution?: string;
  readonly hardwareLabel: string;
  readonly hardwareRequired: boolean;
}

/** A copy of a lesson that Copy to folder… made, and whether its folder still exists, as the language server answers. */
export interface LessonCopy {
  readonly folder: string;
  readonly present: boolean;
}

interface CatalogAnswer {
  readonly entries: ReadonlyArray<CatalogEntry>;
  readonly createdLessonIds: ReadonlyArray<string>;
  readonly lessonCopies?: Readonly<Record<string, ReadonlyArray<LessonCopy>>>;
  readonly copiesProblem?: string | null;
}

/** The gallery with the learner's progress, as the language server answered. */
export interface ExampleCatalog {
  readonly entries: ExampleEntry[];
  /** The lesson ids that count as opened. */
  readonly createdLessonIds: string[];
  /** Each lesson's copies that Copy to folder… made, in the order they were made. */
  readonly lessonCopies: Readonly<Record<string, ReadonlyArray<LessonCopy>>>;
  /** Why the record of copies could not be read, if it could not. */
  readonly copiesProblem?: string;
}

/** The gallery's root in the extension, which the language server reads. */
export function galleryRoot(context: vscode.ExtensionContext): string {
  return vscode.Uri.joinPath(context.extensionUri, "media", "examples").fsPath;
}

/**
 * Loads the gallery with the learner's progress: the language server reads the record of copies in the extension's
 * storage and what an earlier version kept in `globalState`. A manifest that cannot be read rejects; one broken lesson
 * is only unavailable.
 */
export async function loadExampleCatalog(context: vscode.ExtensionContext): Promise<ExampleCatalog> {
  return requestCatalog(context, {
    created: context.globalState.get<string[]>(COMPLETED_CONTROL_LESSONS_KEY, []),
    retained: context.globalState.get<unknown>(CONTROL_LESSON_PROJECTS_KEY, []),
    store: context.globalStorageUri.fsPath,
  });
}

/** The gallery's entries, without the learner's progress. */
export async function loadExamples(context: vscode.ExtensionContext): Promise<ExampleEntry[]> {
  return (await requestCatalog(context, {})).entries;
}

async function requestCatalog(
  context: vscode.ExtensionContext,
  progress: { readonly created?: ReadonlyArray<string>; readonly retained?: unknown; readonly store?: string }
): Promise<ExampleCatalog> {
  const answer = await projectRequest<CatalogAnswer>("trust-lsp.examplesCatalog", {
    root: galleryRoot(context),
    ...progress,
    // Acceptance automation alone names the examples folder, whose copies count as opened lessons (§3.1).
    examples: process.env.TRUST_UX_EXAMPLE_HOME || undefined,
  });
  if (!answer.ok) {
    throw new Error(answer.error);
  }
  return {
    entries: answer.entries.map(toExampleEntry),
    createdLessonIds: [...answer.createdLessonIds],
    lessonCopies: answer.lessonCopies ?? {},
    copiesProblem: answer.copiesProblem ?? undefined,
  };
}

function toExampleEntry(entry: CatalogEntry): ExampleEntry {
  return {
    id: entry.id,
    title: entry.title,
    description: entry.description,
    path: entry.path,
    program: entry.program,
    hardware: entry.hardware,
    tags: entry.tags,
    lesson: entry.lesson,
    lessonAvailability: availabilityOf(entry),
    copyable: entry.copyable,
    execution: entry.execution,
    hardwareLabel: entry.hardwareLabel,
    hardwareRequired: entry.hardwareRequired,
  };
}

function availabilityOf(entry: CatalogEntry): ControlLessonAvailability | undefined {
  const availability = entry.lessonAvailability;
  if (!availability) {
    return undefined;
  }
  return availability.kind === "available"
    ? { kind: "available", lesson: entry.lesson as ControlLesson }
    : { kind: "unavailable", reason: availability.reason, lesson: entry.lesson as ControlLessonSummary | undefined };
}
