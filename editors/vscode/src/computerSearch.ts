// The computer search of the install over SSH (specification 25 §5.2): `trust-runtime discover --only computer --json`
// prints one JSON object per line while it searches, and a quick pick lists the computers as they are found. What the
// search finds and how a find is named are Rust's (specification 11, "Computers"); this module only lists the finds and
// asks which one, or an address.

import { spawn } from "child_process";
import * as readline from "readline";
import * as vscode from "vscode";

/** The pick's first item: it asks for an address instead of naming a found computer. */
const ENTER_ADDRESS = "Enter an address…";
const ADDRESS_PROMPT = "The computer's address, with :<port> when SSH listens on another port than 22";

interface ComputerItem extends vscode.QuickPickItem {
  /** `params.ssh` of the computer's find: the address that the install uses. None on `Enter an address…`. */
  readonly ssh?: string;
}

/** A line of a command's output as an object; a line that is not a JSON object is none. */
export function parseJsonObject(text: string): Record<string, unknown> | undefined {
  try {
    const value: unknown = JSON.parse(text);
    return isRecord(value) ? value : undefined;
  } catch {
    return undefined;
  }
}

/**
 * Lists the computers that the search finds, as it finds them, and answers the SSH address of the one the user
 * chooses, or the address the user types after `Enter an address…`. Answers undefined when the user dismisses either.
 * The search ends when the pick closes.
 */
export async function pickComputer(binary: string): Promise<string | undefined> {
  const pick = vscode.window.createQuickPick<ComputerItem>();
  const enterAddress: ComputerItem = { label: ENTER_ADDRESS };
  // One item per device ID, in the order the devices were first found; a device printed again replaces its item.
  const computers = new Map<string, ComputerItem>();
  pick.items = [enterAddress];
  pick.busy = true;

  const search = spawn(binary, ["discover", "--only", "computer", "--json"], { windowsHide: true });
  search.stderr.resume();
  const searchEnded = (): void => {
    pick.busy = false;
  };
  // A search that cannot run leaves the pick with `Enter an address…`.
  search.on("error", searchEnded);
  search.on("close", searchEnded);
  readline.createInterface({ input: search.stdout }).on("line", (text) => {
    const line = parseJsonObject(text);
    if (!line || typeof line.id !== "string") {
      return;
    }
    if (line.event === "device") {
      const item = computerItem(line);
      if (item) {
        computers.set(line.id, item);
      } else {
        computers.delete(line.id);
      }
    } else if (line.event === "merged") {
      computers.delete(line.id);
    } else {
      return;
    }
    pick.items = [enterAddress, ...computers.values()];
  });

  let chosen: ComputerItem | undefined;
  try {
    chosen = await new Promise<ComputerItem | undefined>((resolve) => {
      pick.onDidAccept(() => {
        const item = pick.selectedItems[0];
        if (item) {
          resolve(item);
        }
      });
      pick.onDidHide(() => resolve(undefined));
      pick.show();
    });
  } finally {
    search.kill();
    pick.dispose();
  }
  if (!chosen) {
    return undefined;
  }
  if (chosen.ssh !== undefined) {
    return chosen.ssh;
  }
  const typed = await vscode.window.showInputBox({ prompt: ADDRESS_PROMPT });
  return typed?.trim();
}

/** The pick's item for a device whose finds hold a computer; none for any other device. */
function computerItem(device: Record<string, unknown>): ComputerItem | undefined {
  const finds: unknown[] = Array.isArray(device.finds) ? device.finds : [];
  for (const find of finds) {
    if (!isRecord(find) || find.protocol !== "computer") {
      continue;
    }
    const ssh = recordOf(find.params).ssh;
    if (typeof ssh !== "string") {
      continue;
    }
    const identity = recordOf(find.identity);
    const address = typeof identity.address === "string" ? identity.address : undefined;
    const name = typeof identity.name === "string" && identity.name !== "" ? identity.name : undefined;
    return {
      label: name ?? address ?? ssh,
      description: address,
      detail: typeof identity.ssh === "string" ? identity.ssh : undefined,
      ssh,
    };
  }
  return undefined;
}

function recordOf(value: unknown): Record<string, unknown> {
  return isRecord(value) ? value : {};
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
