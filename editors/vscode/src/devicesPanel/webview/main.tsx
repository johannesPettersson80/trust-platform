// The webview's entry point.

import React from "react";
import { createRoot } from "react-dom/client";

import { App } from "./App";
import { hostBridge } from "./bridge";
import { Guard } from "./Frame";
import "./panel.css";
import "./canvas/canvas.css";
import "./panes.css";
import "./settings.css";
import "./window.css";
import "./shelf.css";
import "./plant/plant.css";

declare function acquireVsCodeApi(): { postMessage(message: unknown): void };

const container = document.getElementById("root");
if (container === null) {
  throw new Error("Devices & Connections: the root element is missing.");
}
const vscode = acquireVsCodeApi();
const bridge = hostBridge((message) => vscode.postMessage(message));
createRoot(container).render(
  <React.StrictMode>
    <Guard>
      <App bridge={bridge} />
    </Guard>
  </React.StrictMode>,
);
