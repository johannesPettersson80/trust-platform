// The page of the Devices & Connections panel: its script, its style, and what shows until they run
// (specification 25 §5.11).

import { randomBytes } from "crypto";
import * as vscode from "vscode";

export function pageHtml(webview: vscode.Webview, extension: vscode.Uri): string {
  const media = (name: string) =>
    webview.asWebviewUri(vscode.Uri.joinPath(extension, "media", name)).toString();
  const nonce = randomBytes(16).toString("hex");
  const policy = [
    "default-src 'none'",
    `img-src ${webview.cspSource} data:`,
    `style-src ${webview.cspSource} 'unsafe-inline'`,
    `script-src 'nonce-${nonce}'`,
    `font-src ${webview.cspSource} data:`,
  ].join("; ");
  return `<!DOCTYPE html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta http-equiv="Content-Security-Policy" content="${policy}" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>Devices &amp; Connections</title>
    <style>
      html, body, #root { height: 100%; margin: 0; padding: 0; overflow: hidden; }
      body { color: var(--vscode-foreground); background: var(--vscode-editor-background); font-family: var(--vscode-font-family); font-size: 13px; }
      .loading { height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; text-align: center; }
      .loading strong { font-weight: 600; }
      .loading span { color: var(--vscode-descriptionForeground); }
    </style>
    <link rel="stylesheet" href="${media("devicesPanelWebview.css")}" />
  </head>
  <body>
    <div id="root">
      <div class="loading" role="status">
        <strong>Loading your devices...</strong>
        <span>Reading the project's runtime and connections.</span>
      </div>
    </div>
    <script nonce="${nonce}" src="${media("devicesPanelWebview.js")}"></script>
  </body>
</html>`;
}
