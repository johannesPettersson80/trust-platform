// Specification 25 §§2 and 5.2. One process per panel. The Rust projection handles
// source events, identities, merges, and the actions available on a discovery.
import { spawn, type ChildProcess } from "child_process";
import { createInterface } from "readline";
import type * as vscode from "vscode";
import { getBinaryPath } from "../binary";
import { requestCanvasAct } from "./canvasCommands";

interface SearchFacts {
  readonly computers: readonly unknown[];
  readonly endpoints: readonly string[];
  readonly activeEndpoint?: string;
  readonly add_options?: import("./webview/types").NCGraph["addOptions"];
}

export class DeviceSearch {
  private child?: ChildProcess;
  private refreshView?: () => void;
  private announcements?: ChildProcess;
  private nextRead?: NodeJS.Timeout;
  private watch?: () => void;
  private latest: readonly string[] = [];

  get inventory(): readonly string[] {
    return this.latest;
  }

  // The host reads only truST service announcements in the background. Rust
  // interprets the stream and reconciles it with saved and managed programs.
  // Never run the all-source device search on a timer.
  observe(context: vscode.ExtensionContext, redraw: () => void): void {
    if (this.watch) return;
    this.watch = () => {
      if (this.child || this.announcements) return;
      const binary = getBinaryPath(context, "trust-runtime", "runtime.cli.path");
      const child = spawn(binary, ["discover", "--only", "trust_runtime", "--deadline-ms", "3000", "--json"], { windowsHide: true });
      this.announcements = child;
      child.stderr.resume();
      const lines: string[] = [];
      const stream = createInterface({ input: child.stdout });
      stream.on("line", (line) => lines.push(line));
      child.once("error", () => stream.close());
      child.once("close", (code) => {
        if (this.announcements !== child) return;
        this.announcements = undefined;
        if (code === 0) {
          this.latest = lines;
          redraw();
        }
        this.schedule();
      });
    };
    this.watch();
  }

  private schedule(): void {
    if (this.watch && !this.nextRead) {
      this.nextRead = setTimeout(() => {
        this.nextRead = undefined;
        this.watch?.();
      }, 10000);
    }
  }

  private pause(): void {
    clearTimeout(this.nextRead);
    this.nextRead = undefined;
    this.announcements?.kill();
    this.announcements = undefined;
  }

  suspend(): void {
    this.watch = undefined;
    this.pause();
  }

  dispose(): void {
    this.suspend();
    this.dismiss();
    this.latest = [];
  }

  dismiss(): void {
    this.refreshView = undefined;
    this.child?.kill();
    this.child = undefined;
    this.schedule();
  }

  refresh(): void {
    this.refreshView?.();
  }

  start(
    context: vscode.ExtensionContext,
    facts: () => SearchFacts,
    send: (message: unknown) => void
  ): void {
    this.dismiss();
    this.pause();
    const binary = getBinaryPath(context, "trust-runtime", "runtime.cli.path");
    const child = spawn(binary, ["discover", "--json"], { windowsHide: true });
    this.child = child;
    child.stderr.resume();
    const stream = createInterface({ input: child.stdout });
    const lines: string[] = [];
    let running = true;
    let failed = false;
    let pending = false;
    let busy = false;

    // Coalesce bursts. A slow LSP reply must never replace a newer search or
    // resurrect a dismissed preview. Keep the final stream for selective adds.
    const publish = async () => {
      pending = true;
      if (busy) return;
      busy = true;
      try {
        while (pending && this.child === child) {
          pending = false;
          const { activeEndpoint, endpoints, ...workspace } = facts();
          // A stopped simulator has no control endpoint. Undefined in a JSON
          // array turns into null, invalidating the entire discovery request.
          const reply = await requestCanvasAct("device_search", {
            ...workspace, lines: lines.slice(),
            endpoints: activeEndpoint ? [...endpoints, activeEndpoint] : endpoints,
          });
          if (this.child !== child || pending) continue;
          send({
            type: "deviceSearchResults", result: reply.result, running,
            error: failed ? "Device search was interrupted. Try again." : reply.notice?.text,
          });
        }
      } catch {
        if (this.child === child) send({
          type: "deviceSearchResults", running: false, error: "Could not read the search results. Try again.",
        });
      } finally {
        busy = false;
      }
    };
    this.refreshView = () => void publish();
    stream.on("line", (line) => {
      lines.push(line);
      void publish();
    });
    child.on("error", () => { failed = true; });
    child.on("close", (code) => {
      if (this.child !== child) return;
      running = false;
      failed ||= code !== 0;
      if (!failed) this.latest = lines;
      void publish();
    });
  }
}
