// The Web IDE's Hardware canvas adds a module, removes one and applies a preset as edits of io.toml
// (specification 11, I/O configuration routes), on a tank-level runtime of its own (serve-example.mjs,
// fixture web-ide) that serves the IDE itself. Each test gives io.toml its drivers, changes the canvas
// as a user does, and puts io.toml back as it found it. Until 9 December 2026 (checklist G524b) each
// of these saved the whole configuration rebuilt from the canvas's modules: one driver of each name,
// without the comments, with a FALSE safe value added for each output module. The canvas drew one
// module for two drivers of one name, and an EtherCAT bus's slice showed the palette's default values
// in place of the bus's (checklist G551).
import { expect, test } from "@playwright/test";
import {
  anotherWriterWrites,
  api,
  expectToast,
  holdRequests,
  ioToml,
  nextIoSave,
  openIde,
  openModuleEditor,
  recordToasts,
  restoreIoToml,
  settingsSaved,
  showHardware,
  TWO_COUPLERS,
} from "./hardware-io.mjs";

/** The capping station's coupler of TWO_COUPLERS, with the comment above it. */
const CAPPING_COUPLER = `
# The capping station's coupler
[[io.drivers]]
name = "modbus-tcp"

[io.drivers.params]
address = "127.0.0.1:1503" # capping
unit_id = 2
timeout_ms = 500
`;

/** A Modbus/TCP driver as the communication schema starts a new connection, as an add writes it:
 * the empty expected identity is left out, as every save leaves it out. */
const NEW_COUPLER = `
[[io.drivers]]
name = "modbus-tcp"

[io.drivers.params]
address = "127.0.0.1:502"
unit_id = 1
input_start = 0
output_start = 0
timeout_ms = 500
on_error = "fault"
`;

/** A press's own pins, an input and an output, in the `driver` and `params` form. */
const ONE_BOARD = `# The press's own pins
[io]
driver = "gpio"

[io.params]
chip = "/dev/gpiochip0"
inputs = [{ address = "%IX0.0", line = 17 }]
outputs = [{ address = "%QX0.0", line = 27 }]

# The press stops with its valve closed
[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
`;

/** An EtherCAT bus of a coupler and two slices, whose timeouts are not the ones that the palette
 * once filled in (250 and 5 ms). */
const SLICED_BUS = `# The packaging line's EtherCAT bus
[io]
driver = "ethercat"

[io.params]
adapter = "mock"
timeout_ms = 400
cycle_warn_ms = 8

[[io.params.modules]]
model = "EK1100"
slot = 0

[[io.params.modules]]
model = "EL1008"
slot = 1
channels = 8

[[io.params.modules]]
model = "EL2008"
slot = 2
channels = 8
`;

/** TWO_COUPLERS with `driver` written after its last driver. */
function afterTheLastDriver(driver) {
  const safeState = TWO_COUPLERS.indexOf("\n[[io.safe_state]]");
  return `${TWO_COUPLERS.slice(0, safeState)}${driver}${TWO_COUPLERS.slice(safeState)}`;
}

/** The canvas's modules of the driver `driver`, as [label, the place of the driver that each shows]. */
function modulesOf(page, driver) {
  return page.evaluate(
    (driver) =>
      hwState.modules.filter((module) => module.driver === driver).map((module) => [module.label, module.driverIndex]),
    driver,
  );
}

/** Waits until the canvas has read the configuration again after a remove or a preset. */
async function readAgain(page) {
  await page.waitForFunction(() => !hwState.hydrating && hwState.ioRereads === 0, null, { timeout: 30_000 });
}

/** Takes a picture of the page for the test's output. */
function picture(page, name) {
  return page.screenshot({ path: test.info().outputPath(name) });
}

// A module added from the palette is an `add` of its driver: the runtime writes the driver after the
// last one with the values of a new connection, every other line stays, and the module shows what is
// stored. Wrong behaviour caught: the canvas drawing one module for the two couplers; the whole save,
// which merged the three couplers into one and dropped the comments; and a module that shows the
// palette's values in place of the stored ones.
test("a module added from the palette writes its driver after the last one, and every other line stays", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, TWO_COUPLERS);
  try {
    await showHardware(page);
    expect(await modulesOf(page, "modbus-tcp"), "both couplers are drawn").toEqual([
      ["Modbus TCP", 0],
      ["Modbus TCP", 1],
    ]);
    const answer = nextIoSave(page);
    await page.locator('.hw-palette-item[data-hw-type="modbus-tcp"]').dblclick();
    const saved = await answer;
    expect(saved.status(), JSON.stringify(await saved.json())).toBe(200);
    expect(new URL(saved.url()).pathname, "the module's add is an edit of io.toml").toBe("/api/ide/io/edit");
    expect(saved.request().postDataJSON().edit).toEqual({ add: { name: "modbus-tcp" } });
    expect((await saved.json()).result.driver).toBe(2);
    expect((await ioToml(page)).content).toBe(afterTheLastDriver(NEW_COUPLER));

    await expect.poll(() => modulesOf(page, "modbus-tcp")).toEqual([
      ["Modbus TCP", 0],
      ["Modbus TCP", 1],
      ["Modbus TCP-3", 2],
    ]);
    expect(
      await page.evaluate(() => hwState.modules.find((module) => module.driverIndex === 2)?.params),
      "the new module holds the values of the stored driver",
    ).toEqual({
      address: "127.0.0.1:502",
      unit_id: 1,
      input_start: 0,
      output_start: 0,
      timeout_ms: 500,
      on_error: "fault",
    });
    const inspector = await openModuleEditor(page, "modbus-tcp", "Modbus TCP-3");
    await expect(inspector.locator('[data-hw-param="address"]')).toHaveValue("127.0.0.1:502");
    await expect(inspector.locator('[data-hw-param="timeout_ms"]')).toHaveValue("500");
    await picture(page, "module-added.png");
  } finally {
    await restoreIoToml(page, original);
  }
});

// The runtime's own I/O is added once: a digital module added where io.toml holds a GPIO driver names
// that driver and writes nothing, and the canvas shows the stored driver's module in its place, in
// the inspector (specification 11, I/O configuration routes). Wrong behaviour caught: a second GPIO
// driver that claims the board's pins, a card left on the canvas that shows no stored driver, and a
// toast that says Hardware shows the driver while the inspector stays closed.
test("a digital module added where io.toml holds the GPIO driver shows that driver and writes nothing", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, ONE_BOARD);
  try {
    await showHardware(page);
    await recordToasts(page);
    const answer = nextIoSave(page);
    await page.locator('.hw-palette-item[data-hw-type="di-8"]').dblclick();
    const saved = await answer;
    expect(saved.status(), JSON.stringify(await saved.json())).toBe(200);
    expect(saved.request().postDataJSON().edit).toEqual({ add: { name: "gpio" } });
    const { result } = await saved.json();
    expect(result.driver).toBe(0);
    expect(result.revision, "nothing is written").toBe(saved.request().postDataJSON().expected_revision);
    await expectToast(page, /^io\.toml holds the gpio driver already: Hardware shows it\./);
    expect((await ioToml(page)).content).toBe(ONE_BOARD);
    expect(await modulesOf(page, "gpio")).toEqual([
      ["GPIO Inputs", 0],
      ["GPIO Outputs", 0],
    ]);
    // The inspector opens on the stored driver's module, since the canvas draws the runtime's links.
    const inspector = page.locator("#hwPropertyPanel");
    await expect(inspector).toBeVisible();
    await expect(inspector.locator(".hw-prop-stat", { hasText: "Driver" })).toContainText("gpio");
    await expect(inspector.locator('[data-hw-param="chip"]')).toHaveValue("/dev/gpiochip0");
    expect(
      await page.evaluate(() => hwState.modules.find((module) => module.id === hwState.selectedModuleId)?.label),
    ).toBe("GPIO Inputs");
    await picture(page, "own-io-added-once.png");
  } finally {
    await restoreIoToml(page, original);
  }
});

// The inspector's Remove removes the driver that its module shows: the second of two couplers of one
// name goes, with the comment above it, and every other line stays; the canvas then reads the
// configuration again (specification 11, I/O configuration routes). Wrong behaviour caught: a remove
// of the first coupler of the name, and the whole save, which wrote the couplers again without their
// comments.
test("Remove takes the second of two couplers out of io.toml, and every other line stays", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, TWO_COUPLERS);
  try {
    await showHardware(page);
    const inspector = await openModuleEditor(page, "modbus-tcp", "Modbus TCP", 1);
    await expect(inspector.locator('[data-hw-param="unit_id"]'), "the capping station's coupler").toHaveValue("2");
    const remove = inspector.locator('[data-hw-action="remove"]');
    await expect(remove).toHaveText("Remove Module");
    await expect(remove).toHaveAttribute("title", "Removes the modbus-tcp driver from io.toml");
    const answer = nextIoSave(page);
    await remove.click();
    const saved = await answer;
    expect(saved.status(), JSON.stringify(await saved.json())).toBe(200);
    expect(saved.request().postDataJSON().edit).toEqual({ remove: { driver: 1, name: "modbus-tcp" } });
    expect((await ioToml(page)).content).toBe(TWO_COUPLERS.replace(CAPPING_COUPLER, ""));
    await readAgain(page);
    expect(await modulesOf(page, "modbus-tcp")).toEqual([["Modbus TCP", 0]]);
    await picture(page, "second-coupler-removed.png");
  } finally {
    await restoreIoToml(page, original);
  }
});

// A driver that shows as several modules is removed whole, as its inspector's action says: the GPIO
// driver's inputs and outputs. It is the last driver, so the loopback driver takes its place, which a
// runtime without io.toml reads, and the comments and the safe state stay (specification 11, I/O
// configuration routes). Wrong behaviour caught: removing the last module wrote the stored drivers
// back; and an io.toml left without a driver, which the runtime refuses.
test("Remove Driver of the last driver leaves the loopback driver, and the comments and the safe state stay", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, ONE_BOARD);
  try {
    await showHardware(page);
    const inspector = await openModuleEditor(page, "gpio", "GPIO Outputs");
    const remove = inspector.locator('[data-hw-action="remove"]');
    await expect(remove).toHaveText("Remove Driver");
    await expect(remove).toHaveAttribute(
      "title",
      "Removes the gpio driver from io.toml, with its modules: GPIO Inputs, GPIO Outputs",
    );
    await picture(page, "remove-driver.png");
    const answer = nextIoSave(page);
    await remove.click();
    const saved = await answer;
    expect(saved.status(), JSON.stringify(await saved.json())).toBe(200);
    expect(saved.request().postDataJSON().edit).toEqual({ remove: { driver: 0, name: "gpio" } });
    expect((await ioToml(page)).content).toBe(
      ONE_BOARD.replace('driver = "gpio"', 'driver = "loopback"').replace(
        'chip = "/dev/gpiochip0"\ninputs = [{ address = "%IX0.0", line = 17 }]\noutputs = [{ address = "%QX0.0", line = 27 }]\n',
        "",
      ),
    );
    const read = await api(page, "/api/ide/io/config");
    expect(read.drivers.map((driver) => [driver.name, driver.params])).toEqual([["loopback", {}]]);
    await readAgain(page);
    expect(await modulesOf(page, "gpio")).toEqual([]);
  } finally {
    await restoreIoToml(page, original);
  }
});

// A preset puts its driver, with the values of a new connection, in the place of every driver of
// io.toml, and the file's heading and the safe state stay (specification 11, I/O configuration
// routes). The presets show in Hardware's empty state, which a project with a configuration does not
// show (checklist G522), so the journey presses the Simulated preset's button through the page. Wrong
// behaviour caught: the whole save, which dropped the comments and added a FALSE safe value for each
// output module.
test("a preset puts its driver in the place of every driver, and the heading and the safe state stay", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, TWO_COUPLERS);
  try {
    await showHardware(page);
    const answer = nextIoSave(page);
    await page.evaluate(() =>
      [...document.querySelectorAll("#hwPresets button")].find((button) => button.textContent === "Simulated").click(),
    );
    const saved = await answer;
    expect(saved.status(), JSON.stringify(await saved.json())).toBe(200);
    expect(saved.request().postDataJSON().edit).toEqual({ replace: { name: "simulated" } });
    expect((await ioToml(page)).content).toBe(`# Line A field devices

[[io.drivers]]
name = "simulated"

[io.drivers.params]
input_count = 8
output_count = 8
scan_period_ms = 10
mode = "static"

[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
`);
    await readAgain(page);
    expect(await modulesOf(page, "modbus-tcp")).toEqual([]);
    expect(await modulesOf(page, "simulated")).toEqual([["Sim Outputs", 0]]);
    await picture(page, "preset-applied.png");
  } finally {
    await restoreIoToml(page, original);
  }
});

// An EtherCAT bus's slice shows its model and slot, and the bus's fields as the driver holds them; a
// change there is an edit of the bus, which every module of it shows (specification 11, I/O
// configuration routes; checklist G551). Wrong behaviour caught: a slice that showed the palette's
// defaults, a timeout of 250 ms and an empty bus, whatever the driver held.
test("an EtherCAT slice shows its model, its slot and the bus's values, and a change there edits the bus", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, SLICED_BUS);
  try {
    await showHardware(page);
    const inspector = await openModuleEditor(page, "ethercat", "EL1008");
    await expect(inspector.locator(".hw-prop-stat", { hasText: "Model" })).toContainText("EL1008");
    await expect(inspector.locator(".hw-prop-stat", { hasText: "Slot" })).toContainText("1");
    await expect(inspector.locator('[data-hw-param="timeout_ms"]')).toHaveValue("400");
    await expect(inspector.locator('[data-hw-param="cycle_warn_ms"]')).toHaveValue("8");
    expect(JSON.parse(await inspector.locator('[data-hw-param="modules_json"]').inputValue())).toEqual([
      { model: "EK1100", slot: 0 },
      { model: "EL1008", slot: 1, channels: 8 },
      { model: "EL2008", slot: 2, channels: 8 },
    ]);
    const remove = inspector.locator('[data-hw-action="remove"]');
    await expect(remove).toHaveText("Remove Driver");
    await expect(remove).toHaveAttribute(
      "title",
      "Removes the ethercat driver from io.toml, with its modules: EtherCAT Coupler, EL1008, EL2008",
    );
    await picture(page, "ethercat-slice.png");

    const answer = nextIoSave(page);
    const timeout = inspector.locator('[data-hw-param="timeout_ms"]');
    await timeout.fill("450");
    await timeout.press("Tab");
    const saved = await answer;
    expect(saved.status(), JSON.stringify(await saved.json())).toBe(200);
    expect(saved.request().postDataJSON().edit).toEqual({
      set: { driver: 0, name: "ethercat", params: { timeout_ms: 450 } },
    });
    expect((await ioToml(page)).content).toBe(SLICED_BUS.replace("timeout_ms = 400", "timeout_ms = 450"));
    expect(
      await page.evaluate(() =>
        hwState.modules.filter((module) => module.driver === "ethercat").map((module) => module.params.timeout_ms),
      ),
    ).toEqual([450, 450, 450]);
  } finally {
    await restoreIoToml(page, original);
  }
});

// The palette's OPC UA module names no I/O driver, since the runtime's OPC UA server is set in
// runtime.toml: its add is refused with that reason, io.toml stays, and the canvas shows what is
// stored (specification 11, I/O configuration routes). Wrong behaviour caught: an `opcua` driver
// written, which every later save of io.toml refuses.
test("the OPC UA module's add is refused with the reason, and io.toml stays", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, TWO_COUPLERS);
  try {
    await showHardware(page);
    await recordToasts(page);
    const answer = nextIoSave(page);
    await page.locator('.hw-palette-item[data-hw-type="opcua"]').dblclick();
    const refused = await answer;
    expect(refused.status()).toBe(400);
    expect(refused.request().postDataJSON().edit).toEqual({ add: { name: "opcua" } });
    await expectToast(
      page,
      /^Failed to save io\.toml: .*`opcua` is not an I\/O driver: io\.toml holds the drivers of the runtime's inputs and outputs, and a server such as OPC UA is set in runtime\.toml/,
    );
    await expect(page.locator("#ideToast")).toHaveCSS("opacity", "1");
    await picture(page, "opcua-refused.png");
    expect((await ioToml(page)).content).toBe(TWO_COUPLERS);
    await page.waitForFunction(() => !hwState.hydrating && hwState.modules.every((module) => module.driver !== "opcua"), null, {
      timeout: 30_000,
    });
  } finally {
    await restoreIoToml(page, original);
  }
});

// A module added while Hardware reads the configuration again belongs to a canvas that the read
// replaces (specification 11, I/O configuration routes): it is not added, and Hardware says so. Wrong
// behaviour caught: an add saved at a revision that the read replaces, of a module that the read's
// drawing drops.
test("a module added while Hardware reads the configuration again is not added, and Hardware says so", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, TWO_COUPLERS);
  try {
    await showHardware(page);
    await recordToasts(page);
    const saves = [];
    page.on("request", (request) => {
      if (new URL(request.url()).pathname === "/api/ide/io/edit" && request.method() === "POST") saves.push(request.postDataJSON());
    });
    const release = await holdRequests(page, "/api/ide/io/config");
    await settingsSaved(page);
    await page.waitForFunction(() => hwState.hydrating);
    await page.locator('.hw-palette-item[data-hw-type="modbus-tcp"]').dblclick();
    await expectToast(page, /^Hardware is reading the I\/O configuration again: add the module once it shows\./);
    release();
    await page.waitForFunction(() => !hwState.hydrating);
    await page.waitForTimeout(500);
    expect(saves).toEqual([]);
    expect(await modulesOf(page, "modbus-tcp")).toEqual([
      ["Modbus TCP", 0],
      ["Modbus TCP", 1],
    ]);
    expect((await ioToml(page)).content).toBe(TWO_COUPLERS);
  } finally {
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await restoreIoToml(page, original);
  }
});

// A module whose add is not saved stands for no driver, so it leaves the canvas, even where Hardware
// then fails to read the configuration again (specification 11, I/O configuration routes). Wrong
// behaviour caught: a module left on the canvas as being added, whose fields and remove Hardware
// refuses until the next read.
test("a module whose add fails leaves the canvas, even where Hardware cannot read io.toml again", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, TWO_COUPLERS);
  try {
    await showHardware(page);
    await recordToasts(page);
    await page.route((url) => url.pathname === "/api/ide/io/edit", (route) => route.abort());
    // The read after the failed add fails too, as a fault of the canvas's drawing would.
    await page.evaluate(() => {
      window.hwHydrateFromProjectConfig = async () => {
        throw new Error("the configuration could not be drawn");
      };
    });
    await page.locator('.hw-palette-item[data-hw-type="modbus-tcp"]').dblclick();
    await expectToast(page, /^Failed to save io\.toml: /);
    await expectToast(page, /^Failed to read io\.toml: the configuration could not be drawn/);
    expect(await modulesOf(page, "modbus-tcp")).toEqual([
      ["Modbus TCP", 0],
      ["Modbus TCP", 1],
    ]);
    expect(await page.evaluate(() => hwState.modules.filter((module) => module.adding).length)).toBe(0);
    expect((await ioToml(page)).content).toBe(TWO_COUPLERS);
  } finally {
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await restoreIoToml(page, original);
  }
});

// An add that is saved is not a failed save where the canvas fails to show it: Hardware reads the
// configuration again and shows the stored driver (specification 11, I/O configuration routes).
// Wrong behaviour caught: 'Failed to save io.toml' for a driver that io.toml holds, after which a
// user adds it again and gets a second one.
test("an add that is saved but not shown is no failed save, and Hardware reads io.toml again", async ({ page }) => {
  await openIde(page);
  const original = (await ioToml(page)).content;
  await anotherWriterWrites(page, TWO_COUPLERS);
  try {
    await showHardware(page);
    await recordToasts(page);
    // The canvas's showing of the added driver fails, as a fault of its drawing would.
    await page.evaluate(() => {
      window.hwShowAddedDriver = () => {
        throw new Error("the driver could not be drawn");
      };
    });
    const answer = nextIoSave(page);
    await page.locator('.hw-palette-item[data-hw-type="modbus-tcp"]').dblclick();
    expect((await answer).status()).toBe(200);
    expect((await ioToml(page)).content).toBe(afterTheLastDriver(NEW_COUPLER));
    await expect
      .poll(() => modulesOf(page, "modbus-tcp"), { timeout: 20_000 })
      .toEqual([
        ["Modbus TCP", 0],
        ["Modbus TCP", 1],
        ["Modbus TCP", 2],
      ]);
    await page.waitForFunction(() => !hwState.hydrating);
    expect(await page.evaluate(() => window.toasts.filter((text) => text.startsWith("Failed")))).toEqual([]);
  } finally {
    await restoreIoToml(page, original);
  }
});
