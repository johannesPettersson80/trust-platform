// One press, one action (specification 39, §13.5 item 4; §5.7 item 4), against the equipment example in
// simulation on a runtime of its own, whose draining tank raises LT-101's low-level alarms (see
// alarm-list.spec.mjs). Every alarm action the page posts is held back for 3 s, so that the presses fall
// while the first acknowledgement is on its way: its button says Sending… in the pending colour and takes no
// press, the alarm's dialog sends nothing either, and the runtime receives one acknowledgement, which the event
// log records once. Catches a display that sends a pressed action again while it is pending: the runtime refused
// the second acknowledgement and logged it as the operator's action (checklist G421, G422).
import { expect, test } from "@playwright/test";

const ACTIONS = `http://127.0.0.1:${Number(process.env.HMI_SCREEN_ALARM_ACTIONS_PORT || 18487)}`;
const LIST = '[data-object="alarm-list"]';
const LOG = '[data-object="event-log"]';
const HELD_MS = 3_000;

test("an acknowledgement on its way says Sending…, and pressing it again on the row or in the dialog sends nothing", async ({
  page,
}) => {
  const errors = [];
  page.on("pageerror", (error) => errors.push(String(error)));
  const posted = [];
  await page.route("**/api/hmi/alarm", async (route) => {
    posted.push(route.request().postDataJSON());
    await new Promise((resolve) => setTimeout(resolve, HELD_MS));
    await route.continue();
  });
  await page.goto(`${ACTIONS}/hmi/alarms`);
  await page.click('[data-action="login"]');
  await page.fill('[data-part="login"] input[name="user"]', "operator");
  await page.fill('[data-part="login"] input[name="password"]', "operator");
  await page.click('[data-part="login"] button[type="submit"]');
  await expect(page.locator('[data-part="session"]')).toContainText("operator", { timeout: 15_000 });

  const first = page.locator(`${LIST} [data-part="alarm-row"] [data-alarm-action="acknowledge"]`).first();
  await expect(first).toBeVisible({ timeout: 60_000 });
  const alarm = await first.getAttribute("data-alarm");
  const acknowledge = page.locator(`${LIST} [data-alarm-action="acknowledge"][data-alarm="${alarm}"]`);
  await acknowledge.click();
  await expect(acknowledge).toHaveAttribute("data-outcome", "pending");
  await expect(acknowledge).toHaveText("Sending…");
  await page.screenshot({ path: test.info().outputPath("alarm-action-pending.png") });
  // A second press of the button, then Acknowledge in the alarm's dialog, while the first is held back.
  await acknowledge.click();
  await page.click(`${LIST} [data-part="alarm-row"][data-alarm="${alarm}"] [data-column="message"]`);
  await page.click('[data-part="alarm"] [data-action="acknowledge"]');
  await expect(acknowledge).toHaveAttribute("data-outcome", "pending");

  // The runtime's list shows the alarm acknowledged: its button goes.
  await expect(acknowledge).toHaveCount(0, { timeout: 15_000 });
  expect(posted.filter((body) => body.alarm === alarm && body.action === "acknowledge")).toHaveLength(1);
  // The event log records one acknowledgement of the alarm, confirmed, and no refusal.
  const records = page.locator(`${LOG} [data-part="event-row"][data-kind="command"]`, { hasText: alarm });
  await expect(records.locator('[data-part="outcome-mark"][data-outcome="confirmed"]')).toHaveCount(1, {
    timeout: 15_000,
  });
  await expect(records).toHaveCount(1);
  await expect(page.locator(LOG)).not.toContainText("Refused");
  await page.screenshot({ path: test.info().outputPath("alarm-action-acknowledged.png") });
  expect(errors).toEqual([]);
});
