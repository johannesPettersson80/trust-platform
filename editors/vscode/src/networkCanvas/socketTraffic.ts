// A socket block's traffic in Devices & Connections (specification 25 §5.13): the drawer's list and
// its `Save capture…`. `trust-lsp.devicesTraffic` reads the traffic from the block's runtime and
// writes the capture's file (§5.15); this module forwards the drawer's requests, asks where to save,
// and shows the server's answer.

import * as vscode from "vscode";

import { requestCanvasTraffic, type CanvasLiveRuntime } from "./canvasCommands";

/** What the drawer asks: the block's link and the request's number, which its answer repeats. */
export interface TrafficMessage {
  readonly link: string;
  readonly request: number;
}

/** The drawer's request from the webview, or undefined when it names no link. */
export function trafficMessageOf(message: Record<string, unknown>): TrafficMessage | undefined {
  const link = typeof message.link === "string" ? message.link : "";
  const request = typeof message.request === "number" ? message.request : 0;
  return link.length > 0 ? { link, request } : undefined;
}

/** Posts a message to the canvas's webview. */
export type PostToCanvas = (message: Record<string, unknown>) => void;

/** The part of a webview panel that a reply goes through. */
export interface ReplyPanel {
  readonly webview: { postMessage(message: unknown): Thenable<boolean> };
}

/**
 * Posts a reply to `asker`, the panel whose drawer asked, while `open()` is still that panel. A
 * panel closed meanwhile gets nothing, and neither does one opened after it: its drawers count
 * their requests from 1 again, and would take the reply for the answer to one of their own.
 */
export function replyToAsker(asker: ReplyPanel | undefined, open: () => ReplyPanel | undefined): PostToCanvas {
  return (message) => {
    if (asker !== undefined && open() === asker) {
      void asker.webview.postMessage(message);
    }
  };
}

/** Reads the block's kept traffic and answers the drawer its rows, or why there are none. */
export async function readSocketTraffic(
  message: TrafficMessage,
  runtime: CanvasLiveRuntime | undefined,
  post: PostToCanvas,
): Promise<void> {
  const answer = await requestCanvasTraffic({ action: "read", link: message.link, runtime });
  post(
    "ok" in answer
      ? { type: "trafficRows", request: message.request, part: answer.ok }
      : { type: "trafficRows", request: message.request, error: answer.error },
  );
}

/**
 * Asks where to save the block's capture, offering the server's name in the open project's folder,
 * has the server take and write it there, and shows the server's notice or error. The drawer hears
 * when it is done, saved or not.
 */
export async function saveSocketCapture(
  message: TrafficMessage,
  runtime: CanvasLiveRuntime | undefined,
  folder: vscode.Uri | undefined,
  post: PostToCanvas,
): Promise<void> {
  try {
    const named = await requestCanvasTraffic({ action: "name" });
    if ("error" in named) {
      void vscode.window.showWarningMessage(named.error);
      return;
    }
    const name = (named.ok as { file?: unknown }).file;
    const chosen = await vscode.window.showSaveDialog({
      defaultUri: folder && typeof name === "string" ? vscode.Uri.joinPath(folder, name) : folder,
      filters: { "pcapng capture": ["pcapng"] },
      saveLabel: "Save capture",
      title: `Save the traffic of ${message.link}`,
    });
    if (!chosen) {
      return;
    }
    const saved = await requestCanvasTraffic({
      action: "capture",
      link: message.link,
      file: chosen.fsPath,
      runtime,
    });
    const notice = "ok" in saved ? (saved.ok as { notice?: unknown }).notice : undefined;
    if (typeof notice === "string") {
      void vscode.window.showInformationMessage(notice);
    } else {
      void vscode.window.showWarningMessage("error" in saved ? saved.error : "The capture was not saved.");
    }
  } finally {
    post({ type: "trafficSaved", request: message.request });
  }
}
