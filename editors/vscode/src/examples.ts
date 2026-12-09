import * as vscode from "vscode";

import {
  compactExampleDescription,
  controlLessonPositionLabel,
  controlModuleId,
  controlModulesFromEntries,
  type ExampleEntry,
  type GalleryView,
} from "./examples/model";
import { copyExample } from "./examples/copy";
import { openExample } from "./examples/open";
import {
  controlLessonPresentation,
  controlLessonDetail,
} from "./examples/controlLesson";
import { loadExampleCatalog, type ExampleCatalog, type LessonCopy } from "./examples/load";
import { openRetainedControlLessonProject } from "./examples/projectReopening";
import { renderExamplesGalleryHtml } from "./examples/galleryWebview";
import { EXAMPLE_TOPICS, exampleDocumentationUrl, exampleTopicAction } from "./examples/topics";
import { BUNDLED_EXAMPLE_SCHEME, BundledExamplePreviews } from "./examples/bundledFilePreview";
import { renderLessonMarkup } from "./examples/lessonMarkup";

// S-25 — "Start from example": a browsable gallery of bundled starters with hardware badges. Choosing a
// card copies an editable working project and opens it on its program (src/Main.st, or src/lib.rs of a Rust-first
// project, as the language server names it). The user never hand-edits TOML
// to start; a "No hardware" starter is immediately runnable in the Simulator.

export const START_FROM_EXAMPLE_COMMAND = "trust.examples.start";

let examplesPanel: ExamplesGalleryPanel | undefined;

export function registerExamples(context: vscode.ExtensionContext): void {
  const previews = new BundledExamplePreviews(vscode.Uri.joinPath(context.extensionUri, "media", "examples"));
  context.subscriptions.push(
    vscode.workspace.registerTextDocumentContentProvider(BUNDLED_EXAMPLE_SCHEME, previews),
    vscode.commands.registerCommand(START_FROM_EXAMPLE_COMMAND, () =>
      openExamplesGallery(context, previews)
    )
  );
}

async function openExamplesGallery(context: vscode.ExtensionContext, previews: BundledExamplePreviews): Promise<void> {
  let catalog: ExampleCatalog;
  try {
    catalog = await loadExampleCatalog(context);
  } catch (error) {
    void vscode.window.showErrorMessage(
      `Could not load the examples list: ${String(error)}`
    );
    return;
  }
  if (catalog.copiesProblem) {
    void vscode.window.showWarningMessage(catalog.copiesProblem);
  }

  if (!examplesPanel) {
    examplesPanel = new ExamplesGalleryPanel(context, previews);
  }
  examplesPanel.reveal(catalog);
}

class ExamplesGalleryPanel {
  private readonly panel: vscode.WebviewPanel;
  private entries: ExampleEntry[] = [];
  /** The lesson ids that count as opened in the learner's progress, as the language server answered. */
  private createdLessonIds: string[] = [];
  /** Each lesson's copies that Copy to folder… made, as the language server answered. */
  private lessonCopies: Readonly<Record<string, ReadonlyArray<LessonCopy>>> = {};
  private view: GalleryView = { kind: "landing" };
  private visibleFileTargets = new Set<string>();
  private previewGeneration = 0;

  constructor(private readonly context: vscode.ExtensionContext, private readonly previews: BundledExamplePreviews) {
    this.panel = vscode.window.createWebviewPanel(
      "trust.examples",
      "Start from example",
      vscode.ViewColumn.Beside,
      {
        enableScripts: true,
        retainContextWhenHidden: true,
        localResourceRoots: [context.extensionUri],
      }
    );
    this.panel.webview.html = this.html();
    this.panel.onDidDispose(() => {
      this.previewGeneration += 1;
      examplesPanel = undefined;
    });
    this.panel.webview.onDidReceiveMessage((message) => {
      void this.onMessage(message);
    });
  }

  reveal(catalog: ExampleCatalog): void {
    this.show(catalog);
    this.view = { kind: "landing" };
    this.panel.reveal(vscode.ViewColumn.Beside);
    void this.postState();
  }

  private async onMessage(message: unknown): Promise<void> {
    if (!message || typeof message !== "object") {
      return;
    }
    const msg = message as { type?: string; id?: string; target?: unknown };
    switch (msg.type) {
      case "previewLessonFile": {
        if (this.view.kind !== "lesson" || this.view.id !== msg.id || typeof msg.target !== "string" ||
            !this.visibleFileTargets.has(msg.target)) return;
        const entry = this.entries.find(candidate => candidate.id === msg.id);
        if (!entry?.lesson) return;
        const generation = ++this.previewGeneration;
        const stillCurrent = () => this.previewGeneration === generation && this.panel.active && this.view.kind === "lesson" && this.view.id === entry.id;
        try {
          if (!stillCurrent()) return;
          // A source preview must not replace the gallery's own preview tab.
          await vscode.commands.executeCommand("workbench.action.keepEditor");
          if (!stillCurrent()) return;
          const uri = await this.previews.prepare(entry, msg.target, [...this.visibleFileTargets]);
          if (!stillCurrent()) return;
          const document = await vscode.workspace.openTextDocument(uri);
          if (!stillCurrent()) return;
          await vscode.window.showTextDocument(document, { preview: true, viewColumn: this.panel.viewColumn });
        } catch (error) {
          if (stillCurrent()) await this.panel.webview.postMessage({ type: "filePreviewError", id: entry.id,
            message: `Could not preview ${msg.target}: ${error instanceof Error ? error.message : String(error)}` });
        }
        return;
      }
      case "ready":
        await this.postState();
        return;
      case "openControlCurriculum":
        this.view = { kind: "control" };
        await this.postState();
        return;
      case "openControlCourse":
        if (controlModulesFromEntries(this.entries).some((module) => module.id === msg.id)) {
          this.view = { kind: "course", id: msg.id as string };
          await this.postState();
        }
        return;
      case "openControlLesson":
        if (this.controlLessons().some((entry) => entry.id === msg.id)) {
          this.view = { kind: "lesson", id: msg.id as string };
          await this.postState();
        }
        return;
      case "openRetainedProject": {
        const entry = this.entries.find((candidate) => candidate.id === msg.id);
        if (!entry?.lesson) return;
        // Asks the language server again, so that whether each copy still exists is current. Without its answer,
        // nothing is offered or opened.
        if (!(await this.reloadCatalog())) return;
        const result = await openRetainedControlLessonProject(this.lessonCopies[entry.id] ?? []);
        if (result.kind === "missing") {
          const choice = await vscode.window.showWarningMessage(
            `Saved project ${result.projectPath} is missing. Locate moved folder or cancel.`,
            "Locate moved folder",
            "Cancel",
          );
          if (choice === "Locate moved folder") {
            await vscode.commands.executeCommand("workbench.action.files.openFolder");
          }
        }
        return;
      }
      case "browseExamples":
        this.view = { kind: "browse" };
        await this.postState();
        return;
      case "selectTopic":
        if (EXAMPLE_TOPICS.some((topic) => topic.id === msg.id)) {
          this.view = { kind: "browse" };
          await this.panel.webview.postMessage({ type: "topicSelection", topicId: msg.id });
          await this.postState();
        }
        return;
      case "navigateBack":
        this.view = this.parentView();
        await this.postState();
        return;
      case "openExamplesDocumentation":
        {
          const action = exampleTopicAction(String(msg.id ?? ""));
          const topicId = action.type === "openExamplesDocumentation"
            ? action.topicId
            : String(msg.id ?? "");
          await vscode.env.openExternal(vscode.Uri.parse(exampleDocumentationUrl(topicId)));
        return;
        }
      case "openExample": {
        // One click opens the entry (specification 25 §3.1). The language server counts a lesson as opened while its
        // copy is in the examples folder, so the gallery asks it again whenever the window stays.
        const entry = this.entries.find((candidate) => candidate.id === msg.id);
        if (!entry?.copyable) {
          return;
        }
        const opened = await openExample(this.context, entry);
        if (opened === "opened") {
          await this.reloadCatalog();
        } else if (opened === "copy") {
          await this.copyToFolder(entry);
        }
        return;
      }
      case "useExample": {
        const entry = this.entries.find((candidate) => candidate.id === msg.id);
        if (entry?.copyable) {
          await this.copyToFolder(entry);
        }
        return;
      }
    }
  }

  /**
   * Copy to folder… of `entry` (specification 25 §3.1). The language server records a lesson's copy before the window
   * opens it, and counts the lesson as opened while the copy exists. The gallery asks it again whenever the window
   * stays, also when the copy is made but the window did not open it.
   */
  private async copyToFolder(entry: ExampleEntry): Promise<void> {
    await copyExample(this.context, entry);
    if (entry.lesson) {
      await this.reloadCatalog();
    }
  }

  /** Asks the language server for the gallery again and shows its answer in the current view; false without one. */
  private async reloadCatalog(): Promise<boolean> {
    let catalog: ExampleCatalog;
    try {
      catalog = await loadExampleCatalog(this.context);
    } catch (error) {
      void vscode.window.showErrorMessage(`Could not load the examples list: ${String(error)}`);
      return false;
    }
    this.show(catalog);
    await this.postState();
    return true;
  }

  /** Takes the language server's answer as what the gallery shows. */
  private show(catalog: ExampleCatalog): void {
    this.entries = catalog.entries;
    this.createdLessonIds = catalog.createdLessonIds;
    this.lessonCopies = catalog.lessonCopies;
  }

  private controlLessons(): ExampleEntry[] {
    return this.entries
      .filter((entry) => entry.lesson)
      .sort((left, right) =>
        (left.lesson?.sequence ?? 0) - (right.lesson?.sequence ?? 0)
      );
  }

  private parentView(): GalleryView {
    if (this.view.kind === "lesson") {
      const lessonId = this.view.id;
      const lesson = this.entries.find((entry) => entry.id === lessonId);
      const moduleId = lesson?.lesson ? controlModuleId(lesson.path) : undefined;
      return moduleId ? { kind: "course", id: moduleId } : { kind: "control" };
    }
    if (this.view.kind === "course") {
      return { kind: "control" };
    }
    return { kind: "landing" };
  }

  private async postState(): Promise<void> {
    this.previewGeneration += 1;
    const controlLessonCount = this.controlLessons().length;
    this.visibleFileTargets.clear();
    await this.panel.webview.postMessage({
      type: "state",
      view: this.view,
      courses: controlModulesFromEntries(this.entries),
      topics: EXAMPLE_TOPICS.map(({ id, title, description }) => ({ id, title, description })),
      completedLessonIds: this.createdLessonIds,
      examples: this.entries.map((entry) => ({
        id: entry.id,
        title: entry.title,
        description: compactExampleDescription(entry.description),
        hardware: entry.hardware,
        execution: entry.execution,
        hardwareLabel: entry.hardwareLabel,
        hardwareRequired: entry.hardwareRequired,
        tags: entry.tags ?? [],
        lesson: entry.lesson
          ? {
              ...entry.lesson,
              module: controlModuleId(entry.path),
              positionLabel: controlLessonPositionLabel(
                entry.lesson.sequence,
                controlLessonCount
              ),
              presentation: controlLessonPresentation(entry.lesson),
              detail: this.lessonDetail(entry),
              retainedProjectPaths: (this.lessonCopies[entry.id] ?? []).map((copy) => copy.folder),
            }
          : undefined,
        lessonAvailability: entry.lessonAvailability
          ? {
              kind: entry.lessonAvailability.kind,
              reason: entry.lessonAvailability.kind === "unavailable"
                ? entry.lessonAvailability.reason
                : undefined,
            }
          : undefined,
      })),
    });
  }

  private lessonDetail(entry: ExampleEntry) {
    if (!entry.lesson) return undefined;
    const detail = controlLessonDetail(entry.lesson, entry.description);
    if (this.view.kind !== "lesson" || this.view.id !== entry.id) return detail;
    const markup = (text: string) => {
      const result = renderLessonMarkup(text);
      for (const file of result.files) this.visibleFileTargets.add(file);
      return result.html;
    };
    return { ...detail, markup: { description: markup(detail.description), objective: markup(detail.objective),
      expectedObservation: markup(detail.expectedObservation) },
      preview: detail.preview.map(section => ({ ...section, markup: section.paragraphs.map(markup) })) };
  }

  private html(): string {
    return renderExamplesGalleryHtml(this.panel, this.context);
  }
}
