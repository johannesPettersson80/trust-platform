import * as assert from "assert";
import * as vscode from "vscode";

import { attachWebview } from "./control-studio-rendered-harness";
import { languageServerReady } from "./hmiBuilderHost";
import {
  captureRenderedWorkbenchCdp,
  connectCdp,
  devToolsPort,
  evaluateInWebview,
  httpJson,
  pollValue,
  requiredEnvironment,
} from "./plant-rendered-harness";

const ADDRESS = "http://plc.local:8080";
const ADDRESS_FIELD = '[data-part="link"] input[name="link-address"]';
const LINK_FIELD = '[data-part="link"] input[name="link"]';

// Specification 39, §11.2 item 6, in the running editor: the inspector's Link section of the equipment example's
// Overview page and of its pump, with the link and the QR code that the language server makes. The editor tests prove
// the wiring; this journey is for the section's look in VS Code, which its screenshots show. It touches no runtime,
// and the runner lists it only when it is asked for it (TRUST_HMI_LINK_RENDERED_LIST=1).
suite("HMI Builder link rendered", () => {
  test("shows the Link section of a page and of its equipment with the link and the QR code", async function () {
    if (process.env.TRUST_HMI_LINK_RENDERED !== "1") this.skip();
    this.timeout(120000);
    await vscode.extensions.getExtension("trust-platform.trust-lsp")?.activate();
    await languageServerReady();
    await vscode.commands.executeCommand("workbench.action.closeSidebar");
    await vscode.commands.executeCommand("workbench.action.closeAuxiliaryBar");
    const root = vscode.workspace.workspaceFolders![0].uri;
    const port = await devToolsPort(requiredEnvironment("TRUST_PLANT_RENDERED_USER_DATA_DIR"), 15000);
    const connection = await connectCdp((await httpJson(port, "/json/version")).webSocketDebuggerUrl);
    const screenshot = requiredEnvironment("TRUST_CONTROL_STUDIO_RENDERED_SCREENSHOT");
    try {
      await vscode.commands.executeCommand(
        "vscode.openWith",
        vscode.Uri.joinPath(root, "hmi/pages/overview.toml"),
        "trust-lsp.hmiBuilder",
      );
      const session = await attachWebview(connection, port, ADDRESS_FIELD);
      const inner = (body: string) => evaluateInWebview(connection, session, body);
      const text = (selector: string) =>
        inner(`const e=d.querySelector(${JSON.stringify(selector)});return e?e.value||e.textContent:'';`);
      // The section is below the rest of the inspector: bring all of it into view at once, as a user scrolls to it.
      const scrollToLink = async () => {
        await inner(
          "const e=d.querySelector('[data-part=\"link\"]');e.scrollIntoView({block:'end',behavior:'instant'});return 'shown';",
        );
        await new Promise((resolve) => setTimeout(resolve, 300));
      };
      const drawn = () =>
        inner(
          'const i=d.querySelector(\'[data-part="link"] img[data-part="qr"]\');return String(!!i&&i.complete&&i.naturalWidth>0);',
        );

      // The page, without an address: the section asks for one.
      await pollValue(
        "the hint without an address",
        () => inner("return String(!!d.querySelector('[data-part=\"link-hint\"]'));"),
        (value) => value === "true",
        15000,
      );
      await scrollToLink();
      await captureRenderedWorkbenchCdp(connection, screenshot.replace(/\.png$/, "-1-page-address.png"));

      // An address typed and committed with Enter, as in the field.
      await inner(
        `const e=d.querySelector(${JSON.stringify(ADDRESS_FIELD)});e.value=${JSON.stringify(ADDRESS)};` +
          "e.dispatchEvent(new d.defaultView.KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}));return 'typed';",
      );
      await pollValue(
        "the page's link",
        () => text(LINK_FIELD),
        (value) => value === `${ADDRESS}/hmi/overview`,
        15000,
      );
      await pollValue("the page's QR code", drawn, (value) => value === "true", 10000);
      await scrollToLink();
      await captureRenderedWorkbenchCdp(connection, screenshot.replace(/\.png$/, "-2-page-link.png"));

      // The pump, selected on the canvas as a click selects it: its Link section is the equipment's.
      const centre = JSON.parse(
        await inner(
          "const e=d.querySelector('[data-object=\"p-101\"]');if(!e)return 'null';const r=e.getBoundingClientRect();" +
            "return JSON.stringify({x:r.left+r.width/2,y:r.top+r.height/2});",
        ),
      );
      assert.ok(centre, "the pump is drawn on the canvas");
      await inner(
        "const layer=d.querySelector('[data-part=\"editing-layer\"]');const w=d.defaultView;" +
          `const at={clientX:${centre.x},clientY:${centre.y},button:0,bubbles:true,cancelable:true};` +
          "layer.dispatchEvent(new w.MouseEvent('mousedown',at));w.dispatchEvent(new w.MouseEvent('mouseup',at));return 'selected';",
      );
      await pollValue(
        "the equipment's link",
        () => text(LINK_FIELD),
        (value) => value === `${ADDRESS}/hmi?instance=Main.P101`,
        15000,
      );
      await pollValue("the equipment's QR code", drawn, (value) => value === "true", 10000);
      assert.strictEqual(
        await inner(
          "return d.querySelector('[data-part=\"link\"] input[name=\"link\"]').closest('label').textContent;",
        ),
        "Equipment link",
      );
      await scrollToLink();
      await captureRenderedWorkbenchCdp(connection, screenshot.replace(/\.png$/, "-3-equipment-link.png"));
    } finally {
      connection.close();
    }
  });
});
