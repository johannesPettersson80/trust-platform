import * as fs from "fs";
import { spawn } from "child_process";
import * as vscode from "vscode";
import { getBinaryPath } from "./binary";
import {
  formatPlcopenCommandFailure,
  formatPlcopenLaunchError,
} from "./plcopenRuntimeErrors";

type PlcopenExportTarget = "generic" | "ab" | "siemens" | "schneider";
type SimulatedCancelAt = "project" | "output" | "overwrite";

type PlcopenExportArgs = {
  projectUri?: vscode.Uri | string;
  outputUri?: vscode.Uri | string;
  target?: PlcopenExportTarget;
  overwrite?: boolean;
  openOutput?: boolean;
  openReport?: boolean;
  simulateCancelAt?: SimulatedCancelAt;
};

type RuntimeCommandResult = {
  exitCode: number;
  stdout: string;
  stderr: string;
};

type PlcopenExportReply =
  | { status: "confirm_overwrite"; output_path: string }
  | {
      status: "exported";
      summary: string;
      output_path: string;
      source_map_path: string;
      adapter_report_path: string | null;
    };

export const PLCOPEN_EXPORT_COMMAND = "trust-lsp.plcopen.export";

function toUri(value?: vscode.Uri | string): vscode.Uri | undefined {
  if (!value) {
    return undefined;
  }
  if (value instanceof vscode.Uri) {
    return value;
  }
  try {
    if (value.includes("://")) {
      return vscode.Uri.parse(value);
    }
    return vscode.Uri.file(value);
  } catch {
    return undefined;
  }
}

async function promptForProjectFolder(): Promise<vscode.Uri | undefined> {
  const workspaceRoot = vscode.workspace.workspaceFolders?.[0]?.uri;
  const selected = await vscode.window.showOpenDialog({
    canSelectFiles: false,
    canSelectFolders: true,
    canSelectMany: false,
    defaultUri: workspaceRoot,
    openLabel: "Select Export Project Folder",
  });
  return selected?.[0];
}

async function promptForOutputXml(
  projectUri: vscode.Uri
): Promise<vscode.Uri | undefined> {
  const selected = await vscode.window.showSaveDialog({
    defaultUri: vscode.Uri.joinPath(projectUri, "interop", "plcopen.xml"),
    filters: {
      "PLCopen XML": ["xml"],
      "All Files": ["*"],
    },
    saveLabel: "Export PLCopen XML",
  });
  return selected;
}

async function confirmOverwrite(outputUri: vscode.Uri): Promise<boolean> {
  const selected = await vscode.window.showWarningMessage(
    `The output file already exists: ${outputUri.fsPath}\nOverwrite this PLCopen XML export?`,
    { modal: true },
    "Overwrite",
    "Cancel"
  );
  return selected === "Overwrite";
}

function resolveRuntimeBinary(context: vscode.ExtensionContext): string {
  const envPath = process.env.ST_RUNTIME_TEST_BIN?.trim();
  if (envPath && fs.existsSync(envPath)) {
    return envPath;
  }
  return getBinaryPath(context, "trust-runtime", "runtime.cli.path");
}

function runRuntimeCommand(
  binary: string,
  args: string[],
  cwd: string
): Promise<RuntimeCommandResult> {
  return new Promise((resolve, reject) => {
    const child = spawn(binary, args, {
      cwd,
      env: process.env,
      windowsHide: true,
    });

    let stdout = "";
    let stderr = "";

    child.stdout?.setEncoding("utf8");
    child.stderr?.setEncoding("utf8");
    child.stdout?.on("data", (chunk: Buffer | string) => {
      stdout += chunk.toString();
    });
    child.stderr?.on("data", (chunk: Buffer | string) => {
      stderr += chunk.toString();
    });
    child.on("error", reject);
    child.on("close", (code) => {
      resolve({
        exitCode: code ?? -1,
        stdout,
        stderr,
      });
    });
  });
}

async function requestExport(
  binary: string,
  args: string[],
  cwd: string,
  policy: "ask" | "replace"
): Promise<PlcopenExportReply | undefined> {
  let result: RuntimeCommandResult;
  try {
    result = await runRuntimeCommand(binary, [...args, "--if-exists", policy], cwd);
  } catch (error) {
    void vscode.window.showErrorMessage(formatPlcopenLaunchError("export", error));
    return undefined;
  }
  if (result.exitCode !== 0) {
    const detail = (result.stderr || result.stdout).trim();
    void vscode.window.showErrorMessage(
      formatPlcopenCommandFailure("export", result.exitCode, detail)
    );
    return undefined;
  }
  try {
    return JSON.parse(result.stdout) as PlcopenExportReply;
  } catch {
    void vscode.window.showErrorMessage(
      "PLCopen export completed but JSON report could not be parsed."
    );
    return undefined;
  }
}

async function openDocument(uri: vscode.Uri): Promise<void> {
  const doc = await vscode.workspace.openTextDocument(uri);
  await vscode.window.showTextDocument(doc);
}

export function registerPlcopenExportCommand(
  context: vscode.ExtensionContext
): void {
  context.subscriptions.push(
    vscode.commands.registerCommand(
      PLCOPEN_EXPORT_COMMAND,
      async (args?: PlcopenExportArgs) => {
        if (args?.simulateCancelAt === "project") {
          return false;
        }
        const projectUri = toUri(args?.projectUri) ?? (await promptForProjectFolder());
        if (!projectUri) {
          return false;
        }
        if (args?.simulateCancelAt === "output") {
          return false;
        }
        const outputUri =
          toUri(args?.outputUri) ?? (await promptForOutputXml(projectUri));
        if (!outputUri) {
          return false;
        }

        const binary = resolveRuntimeBinary(context);
        const workspaceRoot =
          vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? process.cwd();
        const runtimeArgs = [
          "plcopen",
          "export",
          "--project",
          projectUri.fsPath,
          "--output",
          outputUri.fsPath,
          "--json",
        ];
        if (args?.target) {
          runtimeArgs.push("--target", args.target);
        }

        let reply = await requestExport(binary, runtimeArgs, workspaceRoot, "ask");
        if (reply?.status === "confirm_overwrite") {
          if (args?.simulateCancelAt === "overwrite") {
            return false;
          }
          const overwrite =
            args?.overwrite ?? (await confirmOverwrite(vscode.Uri.file(reply.output_path)));
          if (!overwrite) {
            return false;
          }
          reply = await requestExport(binary, runtimeArgs, workspaceRoot, "replace");
        }
        if (reply?.status !== "exported") {
          return false;
        }
        const exportedOutputUri = vscode.Uri.file(reply.output_path);
        const sourceMapUri = vscode.Uri.file(reply.source_map_path);
        const adapterReportUri = reply.adapter_report_path
          ? vscode.Uri.file(reply.adapter_report_path)
          : undefined;

        if (args?.openOutput) {
          await openDocument(exportedOutputUri);
        }
        if (args?.openReport && adapterReportUri) {
          await openDocument(adapterReportUri);
        }

        const actions = ["Open Export XML", "Open Source Map"];
        if (adapterReportUri) {
          actions.push("Open Adapter Report");
        }
        void vscode.window
          .showInformationMessage(reply.summary, ...actions)
          .then(async (selection) => {
            if (selection === "Open Export XML") {
              await openDocument(exportedOutputUri);
            }
            if (selection === "Open Source Map") {
              await openDocument(sourceMapUri);
            }
            if (selection === "Open Adapter Report" && adapterReportUri) {
              await openDocument(adapterReportUri);
            }
          });

        return true;
      }
    )
  );
}
