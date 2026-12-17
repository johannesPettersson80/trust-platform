// The parts of the Link section that only the extension host can do (specification 39, §11.2 item 6): the run
// target's web server, which the link's address starts as, and the QR code saved to a file the user chooses. The
// link, the code and the file's name are the language server's (`trust-lsp.hmiPageLink`); nothing here makes or
// checks them.

import * as vscode from "vscode";

import { sendRuntimeControlRequest } from "../../runtimeControlClient";
import type { DeployDeps } from "./deploy";
import { webServerAddress } from "./liveOperatorRuntime";

/** Where the workspace remembers the address typed in the Link section. */
export const LINK_ADDRESS_KEY = "trust.hmiBuilder.linkAddress";

/** The address of the selected run target's web server (§11 item 6, §16.2 item 8); none when no run target is
 * selected, for the simulator, which has no web server, and when the runtime does not answer. */
export async function runTargetAddress(deps: DeployDeps): Promise<string | undefined> {
  try {
    const target = await deps.target();
    if (!target || target.simulator) return undefined;
    const topology = await sendRuntimeControlRequest(
      target.endpoint,
      target.token,
      "fleet.topology",
      {},
      { timeoutMs: 5_000 },
    );
    return await webServerAddress(target.endpoint, topology);
  } catch {
    return undefined;
  }
}

/** Asks where to save the QR code's image, offering `fileName` in the project's folder, and writes it there;
 * none when the user closes the dialog. */
export async function saveQrCode(project: vscode.Uri, fileName: string, svg: string): Promise<vscode.Uri | undefined> {
  const target = await vscode.window.showSaveDialog({
    defaultUri: vscode.Uri.joinPath(project, fileName),
    filters: { "SVG image": ["svg"] },
    saveLabel: "Save QR code",
  });
  if (!target) return undefined;
  await vscode.workspace.fs.writeFile(target, new TextEncoder().encode(svg));
  return target;
}
