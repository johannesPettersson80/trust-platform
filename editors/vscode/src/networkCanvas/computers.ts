// Devices & Connections, specification 25 §5.2. The workspace holds Rust's host list,
// independent of runtime endpoints. Only the extension resolves an install button's ID.
import * as vscode from "vscode";
import { getBinaryPath } from "../binary";
import { runComputerCommand } from "../computerInstall";
import { serialChoices } from "../computerSearch";
import { presentCanvasReply, requestCanvasAct, type CanvasTopologyRequest } from "./canvasCommands";

const COMPUTERS = "trust.devices.computers";

export function workspaceComputers(context?: vscode.ExtensionContext): readonly unknown[] {
  return context?.workspaceState.get<readonly unknown[]>(COMPUTERS) ?? [];
}

// Serialize workspace writes so two completed dialogs cannot overwrite one another's list.
let pending = Promise.resolve();
async function saveComputers(
  context: vscode.ExtensionContext,
  op: "add_computer" | "bind_computer",
  args: Record<string, unknown>
): Promise<boolean> {
  const write = pending.then(async () => {
    const reply = await requestCanvasAct(op, { ...args, computers: workspaceComputers(context) });
    void presentCanvasReply(reply);
    const result = reply.result as { computers: unknown[] } | undefined;
    if (!result) return false;
    await context.workspaceState.update(COMPUTERS, result.computers);
    return true;
  });
  pending = write.then(() => undefined, () => undefined);
  return write;
}

export async function addComputer(
  context: vscode.ExtensionContext, name?: string, address?: string
): Promise<boolean> {
  const ssh = address ?? await vscode.window.showInputBox({
    title: "Add computer", prompt: "Enter the computer’s name or IP address, with a port if needed",
    placeHolder: "beaglebone.local",
  });
  if (ssh === undefined) return false;
  return saveComputers(context, "add_computer", { name: name ?? ssh, ssh });
}

export function bindComputer(
  context: vscode.ExtensionContext,
  id: unknown,
  endpoint: string,
  local: Pick<CanvasTopologyRequest, "managed" | "simulator_endpoint">
): Promise<boolean> {
  return saveComputers(context, "bind_computer", { id, endpoint, ...local });
}

export async function installHostRuntime(
  context: vscode.ExtensionContext,
  id: unknown,
  local: Pick<CanvasTopologyRequest, "managed" | "simulator_endpoint">
): Promise<void> {
  const reply = await requestCanvasAct("install_target", { computers: workspaceComputers(context), id });
  void presentCanvasReply(reply);
  const target = reply.result as { ssh: string } | undefined;
  if (!target?.ssh) return;
  await runComputerCommand(context, "install", target, async (endpoint) => {
    if (!(await bindComputer(context, id, endpoint, local))) {
      throw new Error("The runtime could not be linked to the selected host.");
    }
  });
}

export function listSerialPorts(context: vscode.ExtensionContext): Promise<unknown> {
  return serialChoices(getBinaryPath(context, "trust-runtime", "runtime.cli.path"));
}
