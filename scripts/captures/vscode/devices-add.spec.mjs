import fs from "node:fs";
import path from "node:path";
import { expect, test } from "@playwright/test";
import { ensureParent, publicImagePath, repoRoot } from "../lib/paths.mjs";
import { dismissCodeServerChrome, openDevicesAndConnections } from "./helpers.mjs";

// "Add A Device" shows how a Modbus device is added in Devices & Connections, on a shipped project with
// a Simulator and simulated I/O. Each attempt opens a copy of its own, so that the shipped project stays
// as it is even if a save ran, and code-server, which restores the last window of a folder, has nothing
// to restore into it.
const PROJECT = path.join(repoRoot, "examples/memory_marker_counter");
const COPIES = path.join(repoRoot, "scripts/captures/.cache/devices-add");
// The copies as the code-server container sees them: start-code-server.sh mounts the repository there.
const CONTAINER_COPIES = "/workspaces/trust-platform/scripts/captures/.cache/devices-add";
// The screenshots take CSS animations at their end, so that a window is never caught while it opens.
const FINISHED_ANIMATIONS = { animations: "disabled" };

test("capture how a device is added in Devices & Connections", async ({ page }, testInfo) => {
  const picker = publicImagePath("vscode/vscode-add-device-picker.png");
  const form = publicImagePath("vscode/vscode-add-device-modbus-form.png");
  ensureParent(picker);

  const attempt = String(testInfo.retry);
  fs.rmSync(path.join(COPIES, attempt), { recursive: true, force: true });
  fs.cpSync(PROJECT, path.join(COPIES, attempt, "memory_marker_counter"), { recursive: true });
  const response = await page.goto(
    `http://127.0.0.1:8080/?folder=${CONTAINER_COPIES}/${attempt}/memory_marker_counter`,
    { waitUntil: "domcontentloaded" }
  );
  expect(response?.ok()).toBeTruthy();
  await page.locator(".monaco-workbench").waitFor({ timeout: 120_000 });
  await dismissCodeServerChrome(page);

  const canvas = await openDevicesAndConnections(page);
  await expect(canvas.locator(".card").filter({ hasText: "Simulator" }).first()).toBeVisible();

  // The window lists everything that the Simulator can use.
  await canvas.locator("header").getByRole("button", { name: "Add", exact: true }).click();
  const kinds = canvas.locator(".kind");
  await expect(kinds.filter({ hasText: "Modbus" }).first()).toBeVisible({ timeout: 30_000 });
  await page.screenshot({ path: picker, ...FINISHED_ANIMATIONS });

  // Modbus opens its form, which the runtime's schema describes.
  await kinds.filter({ hasText: "Modbus" }).first().click();
  await expect(canvas.locator("form.form").getByText("Unit ID", { exact: true })).toBeVisible({ timeout: 30_000 });
  await page.screenshot({ path: form, ...FINISHED_ANIMATIONS });
});
