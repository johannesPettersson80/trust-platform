// The Web IDE's saves (specification 11, "Unified Web IDE editor save contract"), on a tank-level
// runtime of their own (serve-example.mjs, fixture web-ide). Each test makes a file of its own at
// the project's top and deletes it. The test holds the answer of the file's first save, as a slow
// link to a remote runtime does: the server writes the file at once, and the browser hears of it
// when the test lets the answer through, or never when the answer is lost. Meanwhile the user types
// on.
import { expect, test } from "@playwright/test";

const IDE = `http://127.0.0.1:${Number(process.env.HMI_SCREEN_WEB_IDE_PORT || 18488)}/ide`;

/** Opens the IDE and waits until it has started: its session, its project's files and the editors
 * or the welcome panel it shows first. */
async function start(page) {
  await page.goto(IDE, { waitUntil: "load" });
  await page.waitForFunction(() => typeof state === "object" && state.ready === true, null, { timeout: 60_000 });
}

/** Creates a file in the project's folder with the New File action; the IDE opens it. */
async function createFile(page, name, openedPath = name) {
  await page.locator("#newFileBtn").click();
  await page.locator("#inputModalField").fill(name);
  await page.locator("#inputModalOk").click();
  await expect(page.locator("#editorTitle")).toHaveText(`Editor - ${openedPath}`);
}

/** Types `text` into the active editor, as a user does. */
async function type(page, text) {
  await page.locator("#editorGrid .monaco-editor .view-lines").first().click();
  await page.keyboard.type(text);
}

/** Calls the IDE server's `path` with the page's own session. */
function api(page, path, body) {
  return page.evaluate(
    ([path, body]) =>
      apiJson(path, body === undefined ? { headers: apiHeaders() } : { method: "POST", headers: apiHeaders(), body: JSON.stringify(body) }),
    [path, body],
  );
}

test("a mixed-case POU opens as Structured Text and a backup stays plain text", async ({ page }) => {
  await start(page);
  for (const [path, language] of [["Source.PoU", "trust-st"], ["Backup.st.bak", "plaintext"]]) {
    await createFile(page, `./${path}`, path);
    try {
      expect(await page.evaluate(() => state.activePath)).toBe(path);
      await expect.poll(() => page.evaluate(() => state.editorView.getModel().getLanguageId())).toBe(language);
    } finally {
      await api(page, "/api/ide/fs/delete", { path });
    }
  }
});

/** The text of the open tab `path`. */
function tabText(page, path) {
  return page.evaluate((path) => state.openTabs.get(path).content, path);
}

/** The text of the project's file `path`, as the IDE server reads it. */
async function fileText(page, path) {
  return (await api(page, `/api/ide/file?path=${encodeURIComponent(path)}`)).content;
}

/** Holds the answer of the browser's first save of a file until `release()`. `held` gives the
 * save's request and the version that the server wrote; `requests` lists each save's request, and
 * whether the first answer was still held when it was sent. With `laterSavesFail`, each later save
 * fails as when the link to the runtime drops. */
async function holdFirstSave(page, { laterSavesFail = false } = {}) {
  let holding = false;
  let letThrough;
  const released = new Promise((resolve) => {
    letThrough = resolve;
  });
  let hold;
  const held = new Promise((resolve) => {
    hold = resolve;
  });
  const requests = [];
  await page.route(
    (url) => url.pathname === "/api/ide/file",
    async (route) => {
      const request = route.request();
      if (request.method() !== "POST") {
        await route.continue();
        return;
      }
      requests.push({ body: request.postDataJSON(), whileHeld: holding });
      if (requests.length > 1) {
        await (laterSavesFail ? route.abort("connectionfailed") : route.continue());
        return;
      }
      holding = true;
      const response = await route.fetch();
      hold({ body: requests[0].body, version: (await response.json()).result.version });
      await released;
      await route.fulfill({ response });
    },
  );
  const release = () => {
    holding = false;
    letThrough();
  };
  return { held, release, requests };
}

/** Records, when each save of `path` ends, what the tab shows then: its text, the text that the
 * browser counts as saved, its unsaved-changes dot, the save badge and the file's draft. */
async function recordSaveEnds(page, path) {
  await page.evaluate((path) => {
    window.saveEnds = [];
    document.addEventListener("ide-file-saved", (event) => {
      if (event.detail.path !== path) {
        return;
      }
      const tab = state.openTabs.get(path);
      window.saveEnds.push({
        text: tab.content,
        saved: tab.savedContent,
        dot: document.querySelector(`.ide-tab[aria-label="Open tab ${path}"] .dirty-dot`) !== null,
        badge: document.querySelector("#draftInfo").textContent,
        draft: localStorage.getItem(`${DRAFT_PREFIX}${path}`),
      });
    });
  }, path);
}

/** Loses the answer of the browser's first save of a file, as a slow or broken link to a remote
 * runtime does: the server writes the file, and the browser hears nothing of it. With `how`
 * "timeout" the answer is held past the browser's 6 s limit until `release()`; with "link" the
 * connection resets. `written` gives the save's request and the version that the server wrote;
 * `requests` lists the body of each save. Later saves pass. */
async function loseFirstSaveAnswer(page, how) {
  let letGo;
  const released = new Promise((resolve) => {
    letGo = resolve;
  });
  let lose;
  const written = new Promise((resolve) => {
    lose = resolve;
  });
  const requests = [];
  await page.route(
    (url) => url.pathname === "/api/ide/file",
    async (route) => {
      const request = route.request();
      if (request.method() !== "POST") {
        await route.continue();
        return;
      }
      requests.push(request.postDataJSON());
      if (requests.length > 1) {
        await route.continue();
        return;
      }
      const response = await route.fetch();
      lose({ body: requests[0], version: (await response.json()).result.version });
      if (how === "link") {
        await route.abort("connectionreset");
        return;
      }
      await released;
      // The browser has given the request up: the answer reaches nobody.
      await route.fulfill({ response }).catch(() => {});
    },
  );
  return { written, requests, release: () => letGo() };
}

/** Records each text that the status line shows from now on, in `window.statusLines`. */
async function recordStatusLines(page) {
  await page.evaluate(() => {
    window.statusLines = [];
    const status = document.querySelector("#statusText");
    new MutationObserver(() => window.statusLines.push(status.textContent)).observe(status, {
      childList: true,
      characterData: true,
      subtree: true,
    });
  });
}

/** Waits until the status line has shown `text`. */
async function expectStatusShown(page, text) {
  await expect.poll(() => page.evaluate(() => window.statusLines), { timeout: 15_000 }).toContain(text);
}

/** The conflicts that the status line has shown. */
function conflictsShown(page) {
  return page.evaluate(() => window.statusLines.filter((line) => line.startsWith("Save conflict")));
}

/** Whether the tab `path` shows unsaved changes, and the file's draft. */
function unsavedState(page, path) {
  return page.evaluate(
    (path) => ({
      dot: document.querySelector(`.ide-tab[aria-label="Open tab ${path}"] .dirty-dot`) !== null,
      draft: localStorage.getItem(`${DRAFT_PREFIX}${path}`),
    }),
    path,
  );
}

test("keys typed while a save is under way stay unsaved, with their draft, and the next save writes them", async ({ page }) => {
  const path = "save-probe.st";
  await start(page);
  await createFile(page, path);
  let save;
  try {
    save = await holdFirstSave(page);
    await recordSaveEnds(page, path);
    await type(page, "PROGRAM SaveProbe\n");
    // 800 ms after the last key the IDE saves the file: the server writes it, and its answer waits.
    const first = await save.held;
    await page.keyboard.type("END_PROGRAM\n");
    const typed = await tabText(page, path);
    expect(typed).not.toBe(first.body.content);
    save.release();

    // When the save ends, the tab shows the keys typed meanwhile as unsaved changes and keeps
    // their draft. Until 7 December 2026 (checklist G485) the save counted them as saved and
    // removed their draft, and no later save wrote them: the file kept the first text.
    await page.waitForFunction(() => window.saveEnds.length > 0, null, { timeout: 15_000 });
    expect((await page.evaluate(() => window.saveEnds))[0]).toEqual({
      text: typed,
      saved: first.body.content,
      dot: true,
      badge: "dirty",
      draft: typed,
    });
    await page.screenshot({ path: test.info().outputPath("save-ended-with-later-keys.png") });
    // The next save writes them; then the tab shows no unsaved changes, and the draft is gone.
    await expect.poll(() => fileText(page, path), { timeout: 15_000 }).toBe(typed);
    await expect.poll(() => unsavedState(page, path), { timeout: 15_000 }).toEqual({ dot: false, draft: null });
  } finally {
    save?.release();
    await api(page, "/api/ide/fs/delete", { path });
  }
});

test("keys typed while a save is under way survive a reload, from their draft, when no later save writes them", async ({ page }) => {
  const path = "save-reload-probe.st";
  await start(page);
  await createFile(page, path);
  let save;
  try {
    save = await holdFirstSave(page, { laterSavesFail: true });
    await recordSaveEnds(page, path);
    await type(page, "PROGRAM SaveReloadProbe\n");
    const first = await save.held;
    await page.keyboard.type("END_PROGRAM\n");
    const typed = await tabText(page, path);
    save.release();
    await page.waitForFunction(() => window.saveEnds.length > 0, null, { timeout: 15_000 });

    // The IDE starts again and shows the file's editor from its draft, with the keys typed during
    // the save as unsaved changes. Until 7 December 2026 (checklist G485) the save had removed the
    // draft, and the IDE showed the file's text: the keys were lost.
    await start(page);
    await expect(page.locator("#editorTitle")).toHaveText(`Editor - ${path}`);
    expect(await tabText(page, path)).toBe(typed);
    expect(await unsavedState(page, path)).toEqual({ dot: true, draft: typed });
    expect(await fileText(page, path)).toBe(first.body.content);
    // The save badge says so too; it said "saved" after every start.
    await expect(page.locator("#draftInfo")).toHaveText("dirty");
    await page.screenshot({ path: test.info().outputPath("reload-shows-the-draft.png") });
  } finally {
    save?.release();
    await api(page, "/api/ide/fs/delete", { path });
  }
});

test("text deleted while a save is under way is saved next, though the tab then holds the file's earlier text", async ({ page }) => {
  const path = "save-delete-probe.st";
  await start(page);
  await createFile(page, path);
  let save;
  try {
    save = await holdFirstSave(page);
    await recordSaveEnds(page, path);
    await type(page, "PROGRAM SaveDeleteProbe\n");
    const first = await save.held;
    // The user deletes the text again while the save is under way: the tab holds the empty text
    // that the browser still counts as saved, so no later key asks for a save.
    await page.keyboard.press("ControlOrMeta+A");
    await page.keyboard.press("Delete");
    expect(await tabText(page, path)).toBe("");
    save.release();

    // The file now holds the typed text and the tab the empty one: the tab shows unsaved changes,
    // keeps the empty text as its draft and saves it. Without that, the file kept the typed text,
    // and reloading the IDE brought back what the user had deleted.
    await page.waitForFunction(() => window.saveEnds.length > 0, null, { timeout: 15_000 });
    expect((await page.evaluate(() => window.saveEnds))[0]).toEqual({
      text: "",
      saved: first.body.content,
      dot: true,
      badge: "dirty",
      draft: "",
    });
    await expect.poll(() => fileText(page, path), { timeout: 15_000 }).toBe("");
    await expect.poll(() => unsavedState(page, path), { timeout: 15_000 }).toEqual({ dot: false, draft: null });
  } finally {
    save?.release();
    await api(page, "/api/ide/fs/delete", { path });
  }
});

test("a save asked for while another is under way waits for it and carries the version that it wrote", async ({ page }) => {
  const path = "save-order-probe.st";
  await start(page);
  await createFile(page, path);
  let save;
  try {
    save = await holdFirstSave(page);
    // Each call of the save, and each state of the save badge from here on.
    await page.evaluate(() => {
      window.saveCalls = 0;
      window.badges = [];
      const saveActive = saveActiveTab;
      saveActiveTab = (...options) => {
        window.saveCalls += 1;
        return saveActive(...options);
      };
      const showBadge = updateSaveBadge;
      updateSaveBadge = (kind, text) => {
        window.badges.push(text);
        showBadge(kind, text);
      };
    });
    await type(page, "PROGRAM SaveOrderProbe\n");
    const first = await save.held;
    await page.keyboard.type("END_PROGRAM\n");
    const typed = await tabText(page, path);
    // The later keys ask for a save 800 ms after the last of them, while the first is under way.
    await page.waitForFunction(() => window.saveCalls >= 2, null, { timeout: 15_000 });
    // A save sent now would carry the version that the first save replaces, and the server would
    // refuse it: until 7 December 2026 (checklist G485) the IDE sent it at once and then reported a
    // conflict with the tab's own save. Half a second is time enough for such a request to show,
    // and the first save's answer stays well within the browser's 6 s limit.
    await page.waitForTimeout(500);
    expect(save.requests).toHaveLength(1);
    save.release();

    await expect.poll(() => save.requests.length, { timeout: 15_000 }).toBe(2);
    expect(save.requests[1]).toEqual({
      body: { path, expected_version: first.version, save_id: expect.any(String), content: typed },
      whileHeld: false,
    });
    // Each save carries an id of its own (checklist G488).
    expect(save.requests[1].body.save_id).not.toBe(first.body.save_id);
    await expect.poll(() => fileText(page, path), { timeout: 15_000 }).toBe(typed);
    await expect.poll(() => unsavedState(page, path), { timeout: 15_000 }).toEqual({ dot: false, draft: null });
    const badges = await page.evaluate(() => window.badges);
    expect(badges.filter((badge) => /conflict|failed/.test(badge))).toEqual([]);
    expect(await page.evaluate(() => state.lastFailedAction ?? null)).toBeNull();
  } finally {
    save?.release();
    await api(page, "/api/ide/fs/delete", { path });
  }
});

test("a save written while its answer was lost to the time limit is sent again, and the tab's next save is no conflict", async ({ page }) => {
  const path = "save-timeout-probe.st";
  await start(page);
  await createFile(page, path);
  let save;
  try {
    save = await loseFirstSaveAnswer(page, "timeout");
    await recordStatusLines(page);
    await type(page, "PROGRAM SaveTimeoutProbe\n");
    // 800 ms after the last key the IDE saves the file: the server writes it, and after 6 s the
    // browser gives the save up.
    const first = await save.written;
    await expectStatusShown(page, "Save failed: request timeout after 6000ms");
    expect(await fileText(page, path)).toBe(first.body.content);
    save.release();

    // The user types on. The next save sends the lost one again, unchanged and with its id, which
    // the server answers with the version that it wrote, and then the tab's text with that version.
    // Until 7 December 2026 (checklist G488) it sent the tab's text with the version that the lost
    // save had replaced, and the server refused it as a conflict with that save.
    await page.keyboard.type("END_PROGRAM\n");
    const typed = await tabText(page, path);
    await expectStatusShown(page, `Saved ${path}`);
    await expect.poll(() => fileText(page, path), { timeout: 15_000 }).toBe(typed);
    expect(save.requests[1]).toEqual(first.body);
    expect(save.requests[2]).toMatchObject({ path, expected_version: first.version, content: typed });
    expect(save.requests[2].save_id).not.toBe(first.body.save_id);
    await expect.poll(() => unsavedState(page, path), { timeout: 15_000 }).toEqual({ dot: false, draft: null });
    await page.screenshot({ path: test.info().outputPath("saved-after-lost-answer.png") });

    // The lost save is settled: the save after the next one goes alone.
    await page.keyboard.type("(* one more line *)\n");
    const more = await tabText(page, path);
    await expect.poll(() => fileText(page, path), { timeout: 15_000 }).toBe(more);
    expect(save.requests).toHaveLength(4);
    expect(await conflictsShown(page)).toEqual([]);
  } finally {
    save?.release();
    await api(page, "/api/ide/fs/delete", { path });
  }
});

test("a save written while the link dropped is sent again, and the tab's next save is no conflict", async ({ page }) => {
  const path = "save-link-probe.st";
  await start(page);
  await createFile(page, path);
  let save;
  try {
    save = await loseFirstSaveAnswer(page, "link");
    await recordStatusLines(page);
    await type(page, "PROGRAM SaveLinkProbe\n");
    const first = await save.written;
    // The browser's request fails as the connection resets, after the server wrote the file.
    await expectStatusShown(page, "Save failed: Failed to fetch");
    expect(await fileText(page, path)).toBe(first.body.content);
    // The IDE counts itself offline, and online again once a request of its own is answered.
    await expect.poll(() => page.evaluate(() => state.online), { timeout: 15_000 }).toBe(true);

    await page.keyboard.type("END_PROGRAM\n");
    const typed = await tabText(page, path);
    await expect.poll(() => fileText(page, path), { timeout: 15_000 }).toBe(typed);
    expect(save.requests[1]).toEqual(first.body);
    expect(save.requests[2]).toMatchObject({ path, expected_version: first.version, content: typed });
    await expect.poll(() => unsavedState(page, path), { timeout: 15_000 }).toEqual({ dot: false, draft: null });
    expect(await conflictsShown(page)).toEqual([]);
  } finally {
    save?.release();
    await api(page, "/api/ide/fs/delete", { path });
  }
});

test("Retry after a save whose answer was lost to the time limit saves without a conflict", async ({ page }) => {
  const path = "save-retry-probe.st";
  await start(page);
  await createFile(page, path);
  let save;
  try {
    save = await loseFirstSaveAnswer(page, "timeout");
    await recordStatusLines(page);
    await type(page, "PROGRAM SaveRetryProbe\n");
    const first = await save.written;
    await expectStatusShown(page, "Save failed: request timeout after 6000ms");
    save.release();
    const text = await tabText(page, path);

    // The user asks for the failed save again. Until 7 December 2026 (checklist G488) the server
    // refused it as a conflict with its own write.
    await page.locator("#retryActionBtn").click();
    await expectStatusShown(page, `Saved ${path}`);
    expect(save.requests[1]).toEqual(first.body);
    expect(await fileText(page, path)).toBe(text);
    await expect.poll(() => unsavedState(page, path), { timeout: 15_000 }).toEqual({ dot: false, draft: null });
    expect(await conflictsShown(page)).toEqual([]);
  } finally {
    save?.release();
    await api(page, "/api/ide/fs/delete", { path });
  }
});

test("text deleted after a save whose answer was lost is saved, though the tab held it before that save", async ({ page }) => {
  const path = "save-revert-probe.st";
  await start(page);
  await createFile(page, path);
  let save;
  try {
    save = await loseFirstSaveAnswer(page, "timeout");
    await recordStatusLines(page);
    await type(page, "PROGRAM SaveRevertProbe\n");
    const first = await save.written;
    await expectStatusShown(page, "Save failed: request timeout after 6000ms");
    save.release();

    // The user deletes the text again: the tab holds the empty text that it held before the lost
    // save, but the file holds the lost save's text. The tab shows unsaved changes and saves: the
    // lost save, sent again, and then the empty text. Until 7 December 2026 (checklist G488) the
    // tab counted the empty text as saved and saved nothing, and the file kept the deleted text.
    await page.keyboard.press("ControlOrMeta+A");
    await page.keyboard.press("Delete");
    expect(await tabText(page, path)).toBe("");
    await expect.poll(() => fileText(page, path), { timeout: 15_000 }).toBe("");
    expect(save.requests[1]).toEqual(first.body);
    expect(save.requests[2]).toMatchObject({ path, expected_version: first.version, content: "" });
    await expect.poll(() => unsavedState(page, path), { timeout: 15_000 }).toEqual({ dot: false, draft: null });
    expect(await conflictsShown(page)).toEqual([]);
  } finally {
    save?.release();
    await api(page, "/api/ide/fs/delete", { path });
  }
});
