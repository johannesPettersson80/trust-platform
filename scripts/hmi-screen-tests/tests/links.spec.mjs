// Links to a page or to equipment (specification 39, §11.2), against the equipment example in
// simulation: the address of the display is the link. An instance link opens that equipment's
// panel over its page, a page link opens that page and can outline an object, and a link the
// runtime cannot follow shows the start page with a message at the top that stays until it is
// closed. Nothing is logged in: a link gives no right (§11.2 item 5).
import { expect, test } from "@playwright/test";

const EQUIPMENT = `http://127.0.0.1:${Number(process.env.HMI_SCREEN_EQUIPMENT_PORT || 18481)}`;
const POPUP = '[data-part="popup"]';
const MESSAGE = '[data-part="link-message"]';

/** Opens `link` in a fresh page and collects what the page throws. */
async function open(page, link) {
  const errors = [];
  page.on("pageerror", (error) => errors.push(String(error)));
  await page.goto(`${EQUIPMENT}${link}`);
  await expect(page.locator("[data-object]").first()).toBeVisible({ timeout: 30_000 });
  return errors;
}

test("an instance link opens that equipment's panel over its page, and no message", async ({ page }) => {
  // It catches a link that shows the page without the panel, a panel of another equipment, and a
  // message on a link that was followed.
  const errors = await open(page, "/hmi?instance=Main.P101");
  await expect(page.locator(POPUP)).toBeVisible({ timeout: 15_000 });
  await expect(page.locator(`${POPUP} [data-object="start"]`)).toBeVisible();
  await expect(page.locator('[data-object="p-101"]')).toBeVisible();
  await expect(page.locator(MESSAGE)).toHaveCount(0);
  await page.screenshot({ path: test.info().outputPath("link-equipment.png") });
  expect(errors).toEqual([]);
});

test("a page link opens that page, and a focus outlines the object for a few seconds", async ({ page }) => {
  // §11.2 item 3 and §5.9 item 2. It catches a link that shows the start page for another page, a
  // focus that is not outlined, and an outline that stays.
  const errors = await open(page, "/hmi/alarms");
  await expect(page.locator('[data-object="alarm-list"]')).toBeVisible({ timeout: 15_000 });
  await expect(page.locator('[data-object="p-101"]')).toHaveCount(0);
  await expect(page.locator(MESSAGE)).toHaveCount(0);
  const outlined = await open(page, "/hmi/overview?focus=lic-101");
  await expect(page.locator('[data-object="lic-101"][data-focused="true"]')).toBeVisible({ timeout: 15_000 });
  await page.screenshot({ path: test.info().outputPath("link-focus.png") });
  await expect(page.locator('[data-focused="true"]')).toHaveCount(0, { timeout: 15_000 });
  expect([...errors, ...outlined]).toEqual([]);
});

test("a link to a page or to equipment the project lacks shows the start page with a message that stays until closed", async ({
  page,
}) => {
  // §11.2 item 3. It catches a "not found", a message that goes after a few seconds, one that
  // cannot be closed, and one that does not say what the link named.
  const errors = await open(page, "/hmi/nowhere");
  await expect(page.locator('[data-object="p-101"]')).toBeVisible({ timeout: 15_000 });
  const message = page.locator(MESSAGE);
  await expect(message).toContainText('This link names the page "nowhere", but this project has no such page.');
  await expect(message).toContainText("The start page is shown.");
  await page.screenshot({ path: test.info().outputPath("link-unknown-page.png") });
  await page.waitForTimeout(8_000);
  await expect(message).toBeVisible();
  await message.locator('[data-action="close"]').click();
  await expect(message).toHaveCount(0);
  await expect(page.locator('[data-object="p-101"]')).toBeVisible();

  const equipment = await open(page, "/hmi?instance=Main.Gone");
  await expect(page.locator(MESSAGE)).toContainText('This link names the equipment "Main.Gone"', { timeout: 15_000 });
  await expect(page.locator(POPUP)).toHaveCount(0);
  expect([...errors, ...equipment]).toEqual([]);
});

test("a refused link shows the start page and says it cannot be opened, and uses nothing of the link", async ({
  page,
}) => {
  // §11.2 items 2 and 3: a parameter the display does not know refuses the whole link, the focus
  // that comes with it included. It catches a refused link that is followed in part, and one whose
  // text is shown.
  const errors = await open(page, "/hmi/overview?focus=lic-101&path=Main.Secret");
  await expect(page.locator(MESSAGE)).toContainText("This link cannot be opened here");
  await expect(page.locator(MESSAGE)).not.toContainText("Secret");
  await expect(page.locator('[data-focused="true"]')).toHaveCount(0);
  await page.screenshot({ path: test.info().outputPath("link-refused.png") });
  expect(errors).toEqual([]);
});

test.describe("on a phone, which is what scans a sticker", () => {
  test.use({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true });

  test("the panel of a linked equipment and the message of a link that was not followed fit the screen", async ({
    page,
  }) => {
    // §11.2 and §3.5: a link is opened on a phone. It catches a control of the panel out of the screen's
    // reach, a message wider than the screen or squeezed into half of it, and a close button too small
    // for a finger.
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    const inside = async (locator) => {
      const box = await locator.boundingBox();
      expect(box).not.toBeNull();
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(390);
    };
    await page.goto(`${EQUIPMENT}/hmi?instance=Main.P101`);
    const start = page.locator(`${POPUP} [data-object="start"]`);
    await expect(start).toBeVisible({ timeout: 30_000 });
    await inside(start);
    await page.screenshot({ path: test.info().outputPath("link-equipment-phone.png") });
    await page.goto(`${EQUIPMENT}/hmi/nowhere`);
    const message = page.locator(MESSAGE);
    await expect(message).toBeVisible({ timeout: 30_000 });
    await inside(message);
    // Wide enough to read: the message of a link is not squeezed into half of the screen.
    expect((await message.boundingBox()).width).toBeGreaterThanOrEqual(300);
    const close = await message.locator('[data-action="close"]').boundingBox();
    expect(close.width).toBeGreaterThanOrEqual(44);
    expect(close.height).toBeGreaterThanOrEqual(44);
    await page.screenshot({ path: test.info().outputPath("link-unknown-page-phone.png") });
    expect(errors).toEqual([]);
  });
});
