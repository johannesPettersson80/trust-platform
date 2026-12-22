import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";

import {
  liveValueActionTarget,
} from "../../liveValueActionTarget";

// The ADS port rules (the scan list, which ports answer, probing one port at a time, the port a find
// keeps) are the runtime's `comm.discover` (Rust tests in
// crates/trust-runtime/src/host/search/sources/ads_ports_tests.rs); the tag batch's rules (ports and
// paths kept once and sorted, the batch summary, the tags already imported from the same device, the
// per-port connection names, the import into the project) are `trust-lsp.devicesCanvasAct` and
// `trust-lsp.devicesTopology` (Rust tests in crates/trust-devices/src/canvas/tests.rs and
// crates/trust-devices/src/actions/tests/plans.rs). These tests prove the wiring.

function readJson(relativePath: string): Record<string, unknown> {
  return JSON.parse(
    fs.readFileSync(path.join(__dirname, "..", "..", "..", relativePath), "utf8"),
  ) as Record<string, unknown>;
}

suite("ADS multi-port discovery and existing Live Values contract", function () {
  test("the configurable scan list has the common ADS ports and every search sends it", () => {
    // Specification 11: without a list the ports are 301, 501, 851, 852, 853 and 854.
    const packageJson = readJson("package.json");
    const contributes = packageJson.contributes as Record<string, unknown>;
    const configuration = contributes.configuration as Record<string, unknown>;
    const properties = configuration.properties as Record<string, Record<string, unknown>>;
    assert.deepStrictEqual(
      properties["trust.ads.discoveryPorts"].default,
      [301, 501, 851, 852, 853, 854],
    );
    // The Rust search takes them from there (trust-devices engine::search).
    const facts = fs.readFileSync(
      path.join(__dirname, "..", "..", "..", "src", "devicesPanel", "facts.ts"),
      "utf8",
    );
    assert.match(facts, /ads_discovery_ports:[^\n]*"ads\.discoveryPorts"/, "every request carries the ADS port setting");
  });

  test("ADS globals reuse the existing Live Values write force release actions", () => {
    assert.deepStrictEqual(liveValueActionTarget("global:line1_speed"), {
      kind: "global",
      name: "line1_speed",
    });
    assert.deepStrictEqual(liveValueActionTarget("%IX0.0"), {
      kind: "io",
      address: "%IX0.0",
    });

    const webview = fs.readFileSync(
      path.join(__dirname, "..", "..", "..", "src", "ioPanel.webview.js"),
      "utf8",
    );
    assert.ok(webview.includes('"Write"'));
    assert.ok(webview.includes('"Force"'));
    assert.ok(webview.includes('"Release"'));
    assert.ok(webview.includes('"ADS tags"'));
    assert.ok(
      webview.includes("renderRows(adsEntries"),
      "ADS tags must reuse the ordinary Live Values row renderer"
    );
    assert.ok(
      webview.includes("entry.writable === false"),
      "read-only ADS tags must disable write and force instead of reporting false success"
    );
    // The read-only ADS tag's reason is the language server's (the Rust test in
    // crates/trust-lsp/src/handlers/commands/run_targets/live_values_tests.rs).
  });

  test("Live Values feedback keeps a fixed layout slot", () => {
    const panel = fs.readFileSync(
      path.join(__dirname, "..", "..", "..", "src", "ioPanel.ts"),
      "utf8",
    );
    const webview = fs.readFileSync(
      path.join(__dirname, "..", "..", "..", "src", "ioPanel.webview.js"),
      "utf8",
    );
    const statusRule = /\.status \{([\s\S]*?)\n\s*\}/.exec(panel)?.[1] ?? "";
    assert.match(statusRule, /display: block;/);
    assert.match(statusRule, /height: 27px;/);
    assert.match(statusRule, /visibility: hidden;/);
    assert.match(statusRule, /white-space: nowrap;/);
    assert.match(panel, /\.status:not\(:empty\) \{\s*visibility: visible;/);
    assert.ok(webview.includes("status.title = text;"));
  });

  test("Boolean drafts survive scans and forced rows keep their value controls", () => {
    const webview = fs.readFileSync(
      path.join(__dirname, "..", "..", "..", "src", "ioPanel.webview.js"),
      "utf8",
    );
    assert.ok(webview.includes("editCache.set(key, next);"));
    assert.ok(webview.includes("actions.appendChild(valueControl);"));
    assert.ok(!webview.includes("const valueControl = forced"));
    assert.ok(!webview.includes('writeSlot.className = "value-input-spacer"'));
  });
});
