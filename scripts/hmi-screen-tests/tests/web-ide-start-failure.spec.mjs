// A Web IDE start that fails (specification 11, "Unified Web IDE editor start and status bar
// contract"), on the Web IDE's tank-level runtime (serve-example.mjs, fixture web-ide). The browser
// reaches it under a name of its own, as one opens a runtime by its computer's name; the runtime's
// local authentication admits only localhost and 127.0.0.1 and refuses the IDE's session with a
// hint (checklist G425), so the IDE cannot start. Its own file, since the name needs a browser
// launched with a host rule.
import { expect, test } from "@playwright/test";

const PORT = Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488);
const NAME = "trust-ide.test";

test.use({
  launchOptions: {
    ...(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {}),
    args: [...(process.env.CHROMIUM ? ["--no-sandbox"] : []), `--host-resolver-rules=MAP ${NAME} 127.0.0.1`],
  },
});

test("a start that fails shows its reason in the editor area, in the runtime's words", async ({ page }) => {
  await page.goto(`http://${NAME}:${PORT}/ide`, { waitUntil: "load" });
  const failure = page.locator("#editorStartFailure");
  await expect(failure).toBeVisible({ timeout: 30_000 });
  await expect(failure.locator("h2")).toHaveText("The IDE could not start");
  // Until 6 December 2026 (checklist G431) the reason showed only in the status line, beside a
  // welcome panel whose actions need the session that was refused.
  const reason = page.locator("#editorStartFailureText");
  await expect(reason).toContainText("unauthorized: local authentication admits only");
  await expect(reason).toContainText('set auth = "token" under [runtime.web] in runtime.toml');
  // The status line names the failure too. The message is longer than its space there, so it ends in
  // an ellipsis, and its tooltip holds the whole of it (until 6 December 2026 it had no tooltip).
  const status = page.locator("#statusText");
  await expect(status).toHaveText(`IDE bootstrap failed: ${await reason.textContent()}`);
  const shown = await status.evaluate((element) => ({
    text: element.textContent,
    tooltip: element.title,
    cut: element.scrollWidth > element.clientWidth,
  }));
  expect(shown.cut).toBe(true);
  expect(shown.tooltip).toBe(shown.text);
  await expect(page.locator("#editorWelcome")).toBeHidden();
  await expect(page.locator("#welcomeNewProjectBtn")).toBeHidden();
  await expect(page.locator("#editorStartFailureRetry")).toHaveText("Try again");
  await page.screenshot({ path: test.info().outputPath("start-failure.png") });
});
