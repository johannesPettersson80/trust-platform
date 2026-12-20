// The computer search of the install over SSH (specification 25 §5.2): `trust-runtime discover --only computer --json`
// prints one JSON object per line while it searches, and a quick pick lists the computers as they are found. What the
// search finds and how a find is named are Rust's (specification 11, "Computers"); this module only lists the finds and
// asks which one, or an address.

import { spawn } from "child_process";
import * as readline from "readline";
import * as vscode from "vscode";
import { requestCanvasAct } from "./networkCanvas/canvasCommands";

/** The manual entry: it asks for an address instead of naming a found computer. */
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
export async function pickComputer(binary: string, title?: string): Promise<ComputerItem | undefined> {
  const pick = vscode.window.createQuickPick<ComputerItem>();
  const enterAddress: ComputerItem = { label: ENTER_ADDRESS };
  pick.title = title;
  if (title) pick.placeholder = "Searching for computers…";
  pick.matchOnDescription = true;
  pick.items = [enterAddress];
  pick.busy = true;

  const search = spawn(binary, ["discover", "--only", "computer", "--json"], { windowsHide: true });
  search.stderr.resume();
  const output = readline.createInterface({ input: search.stdout });
  let closed = false;
  const failed = () => {
    if (!closed) {
      pick.placeholder = "Host search unavailable. Enter an address to continue.";
      pick.busy = false;
    }
  };
  search.on("error", failed);
  // Forward the stream in order. Rust handles replacements and merged devices.
  const showResults = async (): Promise<void> => {
    const lines: string[] = [];
    for await (const line of output) {
      if (closed) return;
      lines.push(line);
      const reply = await requestCanvasAct("computer_choices", { lines });
      if (closed) return;
      const result = reply.result as { items: ComputerItem[] } | undefined;
      if (!result) {
        failed();
        return;
      }
      pick.items = title ? [...result.items, enterAddress] : [enterAddress, ...result.items];
    }
    if (!closed) {
      pick.busy = false;
      if (title) pick.placeholder = pick.items.length > 1
        ? "Choose a computer to add to the canvas"
        : "No computers found. Enter a host name or IP address.";
    }
  };
  void showResults().catch(failed);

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
    closed = true;
    output.close();
    search.kill();
    pick.dispose();
  }
  if (!chosen) {
    return undefined;
  }
  if (chosen.ssh !== undefined) {
    return chosen;
  }
  const typed = await vscode.window.showInputBox({ prompt: ADDRESS_PROMPT });
  return typed === undefined ? undefined : { label: typed.trim(), ssh: typed.trim() };
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** Listing the local inventory never opens a serial port. Rust names and checks the choices. */
export async function serialChoices(binary: string, operation: "serial_choices" | "firmware_choices" = "serial_choices"): Promise<unknown> {
  const child = spawn(binary, ["discover", "--only", "serial", "--json"], { windowsHide: true });
  const result = new Promise<number | null>((resolve, reject) => {
    child.once("error", reject);
    child.once("close", resolve);
  });
  child.stderr.resume();
  const lines: string[] = [];
  const output = readline.createInterface({ input: child.stdout });
  output.on("line", (line) => lines.push(line));
  if (await result !== 0) return undefined;
  return (await requestCanvasAct(operation, { lines })).result;
}
