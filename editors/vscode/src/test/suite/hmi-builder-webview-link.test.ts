import * as assert from "assert";
import * as vscode from "vscode";

import type { HmiPageModel } from "../../hmiBuilder/drawing/model";
import { object, Webview } from "./hmiBuilderWebview";

// Specification 39, §11.2 item 6: the inspector's Link section shows the runtime address, the link, Copy link and
// the QR code with Save QR code, as the language server makes them (`trust-lsp.hmiPageLink`, whose rules are
// tested in Rust). These tests prove the wiring and what is shown: the section asks the language server, shows its
// answer unchanged, and sends the copy, the typed address and the image to the editor. The language server answers
// the webview's questions here, as the editor does.

const FILE = "hmi/pages/overview.toml";
const ADDRESS = "http://plc.local:8080";

const PAGE: HmiPageModel = {
  title: "Overview",
  object: [
    object("pump", "pump", [40, 40], [128, 108], { click: { faceplate: "pump", instance: "Main.P101" } }),
    object("plain", "value", [240, 40], [160, 48]),
  ],
  pipe: [],
};

/** What `trust-lsp.hmiPageLink` answers for the page's own link at `address`. */
async function pageLink(address: string, file = FILE): Promise<{ link: string; qr: string; fileName: string }> {
  const answer = await vscode.commands.executeCommand<{ link: string; qr: string; fileName: string }>(
    "trust-lsp.hmiPageLink",
    { action: "page", file, address },
  );
  return answer;
}

function select(view: Webview, at: [number, number]): void {
  view.mouse("mousedown", view.layer(), at[0], at[1]);
  view.mouse("mouseup", view.window, at[0], at[1]);
}

function shownLink(view: Webview): string | undefined {
  return view.query('[data-part="link"] input[name="link"]')?.value;
}

function shownCode(view: Webview): string | undefined {
  const source = view.query('[data-part="link"] img[data-part="qr"]')?.getAttribute("src") as string | undefined;
  const prefix = "data:image/svg+xml;utf8,";
  return source?.startsWith(prefix) ? decodeURIComponent(source.slice(prefix.length)) : undefined;
}

async function opened(address?: string, file = FILE): Promise<Webview> {
  const view = new Webview();
  await view.loaded(PAGE);
  view.send({ type: "link", file, ...(address ? { address } : {}) });
  return view;
}

suite("HMI Builder editor: the Link section in the webview", function () {
  this.timeout(30000);

  test("the page shows the link and the QR code the language server makes, and Copy link and Save QR code send them to the editor", async () => {
    // It catches a link or code made in the webview, a copy of anything but the link, a saved image that is not the
    // shown one, and a file name that is not the language server's.
    const made = await pageLink(ADDRESS);
    const view = await opened(ADDRESS);
    await view.until("the link", () => shownLink(view));
    assert.strictEqual(shownLink(view), "http://plc.local:8080/hmi/overview");
    assert.strictEqual(shownLink(view), made.link);
    assert.strictEqual(shownCode(view), made.qr, "the code is the language server's");
    assert.strictEqual(view.query('[data-part="link"] input[name="link-address"]').value, ADDRESS);
    view.query('[data-part="link"] [data-action="copy-link"]').click();
    view.query('[data-part="link"] [data-action="save-qr"]').click();
    assert.deepStrictEqual(
      view.posted.filter((message) => ["copy", "saveQr"].includes(message.type)),
      [
        { type: "copy", text: "http://plc.local:8080/hmi/overview" },
        { type: "saveQr", svg: made.qr, fileName: "overview-link.svg" },
      ],
    );
  });

  test("there is no Link section until the editor has said which file this is", async () => {
    // It catches a section that asks the language server about a file it does not know.
    const view = new Webview();
    await view.loaded(PAGE);
    assert.strictEqual(view.query('[data-part="link"]'), null);
    assert.ok(!view.posted.some((message) => message.type === "rust" && message.command === "trust-lsp.hmiPageLink"));
  });

  test("a typed address is sent to the editor to remember, and the link follows it", async () => {
    // It catches an address that is not remembered, and a link that does not follow the address typed.
    const view = await opened(ADDRESS);
    await view.until("the link", () => shownLink(view));
    view.type(view.query('[data-part="link"] input[name="link-address"]'), "https://panel.local:8443");
    await view.until("the new link", () => shownLink(view) === "https://panel.local:8443/hmi/overview");
    assert.ok(
      view.posted.some((message) => message.type === "linkAddress" && message.address === "https://panel.local:8443"),
    );
    assert.strictEqual(shownCode(view), (await pageLink("https://panel.local:8443")).qr);
    // Typed with a slash and a capital scheme, it is remembered as the link holds it.
    view.type(view.query('[data-part="link"] input[name="link-address"]'), " HTTP://Plc.Local:8080/ ");
    await view.until("remembered as the link holds it", () =>
      view.posted.some((message) => message.type === "linkAddress" && message.address === "http://Plc.Local:8080"),
    );
    // Cleared, it is forgotten, and the editor's own suggestion applies again.
    view.type(view.query('[data-part="link"] input[name="link-address"]'), "");
    await view.until("forgotten", () =>
      view.posted.some((message) => message.type === "linkAddress" && message.address === ""),
    );
  });

  test("an address the language server refuses shows its reason and no link or code", async () => {
    // §11.2 item 6: no credential is ever part of a link. It catches a link made from a refused address, and a
    // refusal without its reason.
    const view = await opened(ADDRESS);
    await view.until("the link", () => shownLink(view));
    view.type(view.query('[data-part="link"] input[name="link-address"]'), "http://operator:secret@plc.local");
    const problem = await view.until("the reason", () => view.query('[data-part="link-problem"]'));
    assert.match(problem.textContent, /credential/);
    assert.strictEqual(shownLink(view), undefined, "no link");
    assert.strictEqual(shownCode(view), undefined, "no code");
    assert.ok(!view.query('[data-part="link"]').textContent.includes("secret"), "the credential is not shown again");
    await new Promise((resolve) => setTimeout(resolve, 300));
    assert.ok(
      !view.posted.some((message) => message.type === "linkAddress" && String(message.address).includes("secret")),
      "a refused address is not remembered: no credential is kept",
    );
  });

  test("an address the language server accepts is remembered even when the page's name cannot be part of a link", async () => {
    // §11.2 items 2 and 6: the address is the workspace's, not the page's. It catches an address that is forgotten
    // because one page has no link, and a page name that gets a link anyway.
    const view = await opened("", "hmi/pages/my page.toml");
    await view.until("the hint", () => view.query('[data-part="link-hint"]'));
    view.type(view.query('[data-part="link"] input[name="link-address"]'), ADDRESS);
    const problem = await view.until("the reason", () => view.query('[data-part="link-problem"]'));
    assert.match(problem.textContent, /my page/);
    assert.strictEqual(shownLink(view), undefined, "no link to a page whose name a link cannot hold");
    await view.until("remembered", () =>
      view.posted.some((message) => message.type === "linkAddress" && message.address === ADDRESS),
    );
  });

  test("without an address the section asks for one and asks the editor for the run target's", async () => {
    // It catches a section that stays blank without saying what it needs, and one that never asks the editor.
    const view = await opened();
    const hint = await view.until("the hint", () => view.query('[data-part="link-hint"]'));
    assert.match(hint.textContent, /address/);
    assert.strictEqual(shownLink(view), undefined);
    await view.until("the ask", () => view.posted.some((message) => message.type === "linkAsk"));
    view.send({ type: "link", file: FILE, address: ADDRESS });
    await view.until("the link", () => shownLink(view));
    assert.strictEqual(shownLink(view), "http://plc.local:8080/hmi/overview");
  });

  test("an object that opens a panel for an instance has an equipment link; any other object has no Link section", async () => {
    // §11.2 items 1 and 6. It catches a link on an object that opens nothing, and an equipment link that is the
    // page's.
    const view = await opened(ADDRESS);
    await view.until("the page link", () => shownLink(view));
    select(view, [100, 90]);
    await view.until("the equipment link", () => shownLink(view)?.includes("instance"));
    assert.strictEqual(view.query('input[name="id"]').value, "pump");
    assert.strictEqual(shownLink(view), "http://plc.local:8080/hmi?instance=Main.P101");
    assert.strictEqual(
      view.query('[data-part="link"] input[name="link"]').closest("label").textContent,
      "Equipment link",
    );
    select(view, [300, 60]);
    await view.until("the inspector of the other object", () => view.query('input[name="id"]')?.value === "plain");
    await new Promise((resolve) => setTimeout(resolve, 200));
    assert.strictEqual(view.query('[data-part="link"]'), null, "an object that opens no panel has none");
  });

  test("a popup or a panel file has no Link section", async () => {
    // §11.2 item 6: the language server says there is no page link. It catches a link to a file the runtime does
    // not serve as a page.
    for (const file of ["hmi/popups/pump.toml", "hmi/panels/pump.toml"]) {
      const view = await opened(ADDRESS, file);
      await view.until("the question", () =>
        view.posted.some((message) => message.type === "rust" && message.command === "trust-lsp.hmiPageLink"),
      );
      await new Promise((resolve) => setTimeout(resolve, 300));
      assert.strictEqual(view.query('[data-part="link"]'), null, file);
    }
  });
});
