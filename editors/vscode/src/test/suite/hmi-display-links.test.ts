import * as assert from "assert";

import type { LinkOutcome, PageData } from "../../hmiBuilder/display/runtimeDisplay";
import { click, Host, openedWith, settle } from "./hmiDisplayHost";

// Specification 39, §11.2: the display sends the address it was opened with as a link and takes
// everything from the runtime's answer: the page, the language, the outline, the panel to open and
// the message of a link that could not be followed. It reads nothing of the address itself.

const PAGE: PageData = {
  screen: { size: [1280, 720], theme: "dark" },
  pages: ["overview"],
  navigation: [{ name: "overview", title: "Overview" }],
  bundle: "v1",
  language: "en",
  languages: [
    { tag: "en", name: "English" },
    { tag: "sv", name: "Svenska" },
  ],
  texts: {},
  page: {
    name: "overview",
    model: {
      title: "Overview",
      object: [
        {
          id: "p-101",
          type: "pump",
          at: [40, 40],
          size: [128, 108],
          rotation: 0,
          bind: { running: { path: "Main.P101.Running", direction: "read" } },
          click: { faceplate: "pump" },
        },
      ],
      pipe: [],
    },
  },
  errors: [],
};

const FACEPLATE = {
  popup: {
    name: "faceplate:overview/p-101",
    model: { title: "P101 — Pump", size: [400, 300], object: [], pipe: [] },
  },
  errors: [],
  bundle: "v1",
};

const UNKNOWN_PAGE = 'This link names the page "{name}", but this project has no such page. The start page is shown.';
const UNKNOWN_EQUIPMENT =
  'This link names the equipment "{name}", but no page of this project opens a panel for it. The start page is shown.';
const REFUSED = "This link cannot be opened here: it is not a link to a page or to equipment. The start page is shown.";

function answered(link: LinkOutcome | undefined, more: Partial<PageData> = {}): Host {
  return new Host({ ...PAGE, ...(link ? { link } : {}), ...more });
}

suite("HMI display: links to a page or to equipment", () => {
  test("the address is sent whole as a link, its query and fragment included, with this browser's language", async () => {
    // It catches a display that reads the page name itself and sends `name=`, one that drops the
    // query or the fragment (so that the runtime could never refuse them), and one that forgets
    // the browser's own choice of language.
    const host = answered({ kind: "page" });
    Object.assign(host.location, { pathname: "/hmi/overview", search: "?focus=p-101", hash: "#top" });
    host.stored["trust-hmi-language"] = "sv";
    await openedWith(host);
    assert.strictEqual(host.fetched[0], "/api/hmi/page?link=%2Fhmi%2Foverview%3Ffocus%3Dp-101%23top&lang=sv");

    const start = answered({ kind: "start" });
    Object.assign(start.location, { pathname: "/hmi" });
    await openedWith(start);
    assert.strictEqual(start.fetched[0], "/api/hmi/page?link=%2Fhmi");
  });

  test("a link that was not followed shows the page the runtime chose, with a message in the display's language that stays until it is closed", async () => {
    // §11.2 item 3. It catches a message that goes after a few seconds, one that is not closable,
    // one in English on a display in Swedish, and one that does not name what the link named.
    const swedish = "Länken pekar på sidan ”{name}”, men det här projektet har ingen sådan sida. Startsidan visas.";
    const host = answered(
      { kind: "unknown_page", name: "nowhere" },
      { language: "sv", texts: { [UNKNOWN_PAGE]: swedish } },
    );
    const { root, window } = await openedWith(host);
    try {
      assert.ok(root.querySelector('[data-object="p-101"]'), "the page the runtime chose is drawn");
      const message = root.querySelector('[data-part="link-message"]');
      assert.ok(message, "a message at the top");
      assert.strictEqual(
        message.textContent?.replace("✕", ""),
        "Länken pekar på sidan ”nowhere”, men det här projektet har ingen sådan sida. Startsidan visas.",
      );
      host.advance(120_000);
      await settle(host);
      assert.ok(root.querySelector('[data-part="link-message"]'), "it stays until it is closed");
      const close = root.querySelector('[data-part="link-message"] [data-action="close"]');
      assert.ok(close, "it can be closed");
      click(window, close);
      assert.strictEqual(root.querySelector('[data-part="link-message"]'), null, "closed");
      assert.ok(root.querySelector('[data-object="p-101"]'), "the page stays");
    } finally {
      window.close();
    }
  });

  test("each way a link is not followed has its own message, naming what the link named", async () => {
    // §11.2 item 3: an unknown page, an instance no page opens a panel for, and a refused link
    // (which names nothing: its text is never shown).
    for (const [link, text] of [
      [{ kind: "unknown_page", name: "nowhere" }, UNKNOWN_PAGE.replace("{name}", "nowhere")],
      [{ kind: "unknown_instance", name: "Main.Gone" }, UNKNOWN_EQUIPMENT.replace("{name}", "Main.Gone")],
      [{ kind: "refused" }, REFUSED],
    ] as Array<[LinkOutcome, string]>) {
      const { root, window } = await openedWith(answered(link));
      try {
        assert.strictEqual(root.querySelector('[data-part="link-message"] span')?.textContent, text, link.kind);
      } finally {
        window.close();
      }
    }
  });

  test("a link that was followed shows no message, nor does an answer without a link", async () => {
    // It catches a message on a link that worked, and a display that fails on a runtime that says
    // nothing of the link.
    for (const link of [
      { kind: "start" },
      { kind: "page" },
      { kind: "page", focus: "p-101" },
      { kind: "faceplate", faceplate: "overview/p-101", name: "Main.P101" },
      undefined,
    ] as Array<LinkOutcome | undefined>) {
      const host = answered(link);
      host.popups["faceplate:overview/p-101"] = FACEPLATE;
      const { root, window } = await openedWith(host);
      try {
        assert.strictEqual(root.querySelector('[data-part="link-message"]'), null, JSON.stringify(link));
      } finally {
        window.close();
      }
    }
  });

  test("a link to equipment opens that equipment's panel over the page, named by the answer", async () => {
    // §11.2 item 3 and §8.7 item 4: the panel is the one a click on that object opens. It catches
    // a panel that is not opened, one named by anything but the answer's address, and a page link
    // that opens a panel.
    const host = answered({ kind: "faceplate", faceplate: "overview/p-101", name: "Main.P101" });
    host.popups["faceplate:overview/p-101"] = FACEPLATE;
    const { root, window } = await openedWith(host);
    try {
      assert.ok(host.fetched.includes("/api/hmi/popup?faceplate=overview%2Fp-101"), host.fetched.join("\n"));
      assert.strictEqual(root.querySelector('[data-part="popup-title"]')?.textContent, "P101 — Pump");
    } finally {
      window.close();
    }
    const plain = answered({ kind: "page" });
    const opened = await openedWith(plain);
    try {
      assert.ok(!plain.fetched.some((url) => url.startsWith("/api/hmi/popup")), "no panel for a page link");
      assert.strictEqual(opened.root.querySelector('[data-part="popup-title"]'), null);
    } finally {
      opened.window.close();
    }
  });

  test("the object to outline is the one the answer names, and the address is not read", async () => {
    // §11.2 item 4: `focus` comes from the answer. It catches a display that reads `?focus=` from
    // its own address, and an outline that stays beyond five seconds (§5.9 item 2).
    const host = answered({ kind: "page", focus: "p-101" });
    Object.assign(host.location, { pathname: "/hmi/overview", search: "?focus=other" });
    const { root, window } = await openedWith(host);
    try {
      assert.ok(root.querySelector('[data-object="p-101"][data-focused="true"]'), "outlined");
      host.advance(5000);
      await settle(host);
      assert.strictEqual(root.querySelector('[data-focused="true"]'), null, "the outline goes after five seconds");
    } finally {
      window.close();
    }
    const unread = answered({ kind: "page" });
    Object.assign(unread.location, { pathname: "/hmi/overview", search: "?focus=p-101" });
    const without = await openedWith(unread);
    try {
      assert.strictEqual(without.root.querySelector('[data-focused="true"]'), null, "nothing the answer asks for");
    } finally {
      without.window.close();
    }
  });

  test("a link that fixes the language leaves no language button, and the address is not read for it", async () => {
    // §14.5 item 5, §11.2 item 4: `pinned` comes from the answer. It catches a display that reads
    // `?lang=` itself (a button missing for a `lang` the project lacks, or shown for one it has).
    const pinned = answered({ kind: "page", pinned: true }, { language: "sv" });
    const fixed = await openedWith(pinned);
    try {
      assert.strictEqual(fixed.root.querySelector('[data-action="language"]'), null, "no language button");
    } finally {
      fixed.window.close();
    }
    const open = answered({ kind: "page" });
    Object.assign(open.location, { pathname: "/hmi/overview", search: "?lang=de" });
    const chosen = await openedWith(open);
    try {
      assert.ok(chosen.root.querySelector('[data-action="language"]'), "the language button: nothing was fixed");
    } finally {
      chosen.window.close();
    }
  });
});
