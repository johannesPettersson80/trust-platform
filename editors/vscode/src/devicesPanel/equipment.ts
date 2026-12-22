// The connections of a piece of equipment on an HMI page (specification 39 §21.3), which the HMI
// Builder opens beside the devices. They belong to the page: what is applied here joins the page's
// unsaved edit. The channels of the devices stay with the devices.

import * as vscode from "vscode";

import { type EquipmentChanges, EquipmentEditorBridge } from "../hmiBuilder/editor/equipmentDetails";

/** The equipment, on a page of a project; both by their URI. */
export interface EquipmentFocus {
  readonly project: string;
  readonly page: string;
  readonly instance: string;
}

/** What the panel asks about the equipment that is open. */
interface EquipmentRequest {
  readonly verb?: "refresh" | "apply" | "return" | "close";
  readonly revision?: number;
  readonly signals?: Record<string, unknown>;
}

const MOST_SIGNALS = 64;

export class EquipmentPane {
  private open?: { bridge: EquipmentEditorBridge; instance: string; page: vscode.Uri };
  /** An answer for equipment that is not open any more is dropped. */
  private generation = 0;

  constructor(private readonly post: (message: object) => void) {}

  dispose(): void {
    this.generation++;
    this.open?.bridge.dispose();
    this.open = undefined;
  }

  async show({ project: projectUri, page: pageUri, instance }: EquipmentFocus): Promise<void> {
    const project = vscode.Uri.parse(projectUri);
    const page = vscode.Uri.parse(pageUri);
    if (
      vscode.workspace.getWorkspaceFolder(project) === undefined ||
      page.scheme !== project.scheme ||
      page.authority !== project.authority ||
      !page.path.startsWith(`${project.path}/hmi/`) ||
      !page.path.endsWith(".toml")
    ) {
      throw new Error("Select equipment on an HMI page of the open project.");
    }
    this.dispose();
    const generation = this.generation;
    const document = await vscode.workspace.openTextDocument(page);
    if (generation !== this.generation) {
      return;
    }
    const bridge = new EquipmentEditorBridge(project, document, (message) => {
      if (generation !== this.generation) {
        return;
      }
      if (message.type === "equipmentDetails") {
        const { details, error } = message;
        this.post({ type: "equipment", instance, details, error });
      } else if (message.type === "equipmentConfigured") {
        this.post({ type: "equipment", instance, applied: { error: message.error } });
      }
    });
    this.open = { bridge, instance, page };
    this.post({ type: "equipment", instance });
    await bridge.inspect(instance);
  }

  async handle({ verb, revision, signals }: EquipmentRequest): Promise<void> {
    if (this.open === undefined) {
      return;
    }
    const { bridge, instance, page } = this.open;
    switch (verb) {
      case "refresh":
        return bridge.inspect(instance);
      case "return":
        await vscode.commands.executeCommand("vscode.openWith", page, "trust-lsp.hmiBuilder");
        return;
      case "close":
        return this.dispose();
      case "apply": {
        const values = Object.values(signals ?? {});
        if (
          typeof revision === "number" &&
          values.length <= MOST_SIGNALS &&
          values.every((value) => typeof value === "string")
        ) {
          await bridge.configure(
            instance,
            { signals: signals as NonNullable<EquipmentChanges["signals"]> },
            revision,
          );
        }
        return;
      }
      default:
        return;
    }
  }
}
