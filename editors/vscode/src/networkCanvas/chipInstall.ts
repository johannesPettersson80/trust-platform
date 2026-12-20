// First installation (specification 34 TARGET-04). Rust lists supported ports,
// checks the firmware folder and identifies the actual chip before writing.
import { execFile } from "child_process";
import { promisify } from "util";
import * as vscode from "vscode";
import { getBinaryPath } from "../binary";
import { serialChoices } from "../computerSearch";

interface ChipPort extends vscode.QuickPickItem {
  readonly port: string;
  readonly chip: string;
}

export async function installChip(context: vscode.ExtensionContext): Promise<void> {
  const binary = getBinaryPath(context, "trust-runtime", "runtime.cli.path");
  try {
    const reply = await serialChoices(binary, "firmware_choices") as { items: ChipPort[] } | undefined;
    if (!reply) {
      void vscode.window.showErrorMessage("Could not list USB devices. Reconnect the board and try again.");
      return;
    }
    if (!reply.items.length) {
      void vscode.window.showInformationMessage("Connect a supported chip by USB to install truST.");
      return;
    }
    const selected = await vscode.window.showQuickPick(reply.items, {
      title: "Install truST on a chip", placeHolder: "Choose the USB port for the new installation",
    });
    if (!selected) return;
    const [folder] = (await vscode.window.showOpenDialog({
      title: `Choose the truST firmware folder for ${selected.label}`,
      canSelectFiles: false, canSelectFolders: true, canSelectMany: false,
    })) ?? [];
    if (!folder) return;
    const install = "Install firmware";
    const confirm = await vscode.window.showWarningMessage(
      `Install truST on ${selected.label} at ${selected.port}?`,
      { modal: true, detail: `This replaces the bootloader and firmware, then restarts the board.\n\n${folder.fsPath}` },
      install
    );
    if (confirm !== install) return;
    await vscode.window.withProgress({
      location: vscode.ProgressLocation.Notification,
      title: `Installing truST on ${selected.label} at ${selected.port}…`,
    }, async () => {
      await promisify(execFile)(binary, ["firmware", "install", "--chip", selected.chip,
        "--port", selected.port, "--", folder.fsPath], { windowsHide: true });
    });
    void vscode.window.showInformationMessage("Firmware installed. Search for devices to connect the runtime.");
  } catch (error) {
    void vscode.window.showErrorMessage(error instanceof Error ? error.message : "The firmware installation failed.");
  }
}
