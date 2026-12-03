import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";

import { renderControlStudioHtml, type ControlStudioView } from "../../controlStudio/panelTemplate";
import { applyStudioTargetLabel } from "../../controlStudio/webview/studioTargetLabel";
import type { CanvasFleet } from "../../networkCanvas/fleetModel";
import { canvasGraph } from "../../networkCanvas/graphData";
import { canvasTopologyRequest } from "../../networkCanvas/networkCanvasPanel";
import { runtimeLifecycleService } from "../../runtimeLifecycle";
import {
  announceSimulationSpeedRead,
  latestSimulatorSpeedRead,
  onDidReadSimulationSpeed,
  type SimulationSpeedRead,
} from "../../simulationSpeed";
import { SIMULATOR_RUNTIME_ID } from "../../trustHomeModel";

const extensionRoot = path.resolve(__dirname, "..", "..", "..");

function readSource(...segments: string[]): string {
  return fs.readFileSync(path.join(extensionRoot, "src", ...segments), "utf8");
}

suite("Control Studio final wiring", () => {
  test("a status read announces the runtime's speed and keeps the simulator's latest read", () => {
    const seen: SimulationSpeedRead[] = [];
    const subscription = onDidReadSimulationSpeed(read => { seen.push(read); });
    try {
      const read: SimulationSpeedRead = { runtimeId: SIMULATOR_RUNTIME_ID, simulated: true, configured: 10, achieved: 7,
        speedText: "×7 of ×10", speedBehind: true };
      announceSimulationSpeedRead(read);
      assert.deepStrictEqual(seen, [read], "each announced read reaches the subscriber once");
      assert.deepStrictEqual(latestSimulatorSpeedRead(), read, "the canvas reads the simulator's latest status");
    } finally {
      subscription.dispose();
    }
  });

  test("the speed event comes from the status-bar read and adds no timer of its own", () => {
    const runtimeControls = readSource("runtimeControls.ts");
    assert.ok(runtimeControls.includes("announceSimulationSpeedRead({ runtimeId: selected.id, ...speed })"),
      "the status-bar read announces every status it gets");
    assert.strictEqual(runtimeControls.split("setInterval(").length - 1, 1, "the status bar keeps its one existing speed timer");
    assert.ok(runtimeControls.includes("SPEED_REFRESH_INTERVAL_MS"), "the timer keeps the existing 1.5 s cadence");
    assert.ok(!readSource("simulationSpeed.ts").includes("setInterval("), "the speed module adds no timer");
  });

  test("the label message uses the envelope and scope fields the other host messages use", () => {
    const panelSource = readSource("controlStudio", "panel.ts");
    assert.ok(panelSource.includes('kind: "control-studio.target-label"'), "the label has its own message kind");
    assert.ok(panelSource.includes("expectedLoopRevision: loop.revision") && panelSource.includes("editorSessionId, loopId: loop.id"),
      "the label carries the loop scope the page checks");
  });

  test("the Control Studio page renders the label it is given and updates only that element", () => {
    const view: ControlStudioView = {
      cspSource: "vscode-resource:", nonce: "nonce", chartScript: "chart.js", workflowScript: "workflow.js",
      project: "project", session: "session", revision: "1", loop: "loop", loopRevision: "1", processUnit: "", outputUnit: "",
      targetLabel: "Simulation ×10",
    };
    const html = renderControlStudioHtml(view);
    assert.ok(html.includes("data-studio-target") && html.includes("Simulation ×10"), "the template renders the initial label");
    const unlabelled = renderControlStudioHtml({ ...view, targetLabel: undefined });
    assert.ok(/data-studio-target[^>]*hidden/.test(unlabelled),
      "without a label the element still exists, hidden, so a later label has a place");

    const element = { textContent: "Simulation ×10" };
    const root = { querySelector: (selector: string) => (selector === "[data-studio-target]" ? element : null) };
    assert.strictEqual(applyStudioTargetLabel(root, { label: "Simulation ×7 of ×10" }), true);
    assert.strictEqual(element.textContent, "Simulation ×7 of ×10", "the page sets the label text");
    assert.strictEqual(applyStudioTargetLabel({ querySelector: () => null }, { label: "Physical" }), false,
      "a page without the label element has nothing to update");
    assert.strictEqual(applyStudioTargetLabel(root, { label: 7 }), false, "a label must be text");
    assert.strictEqual(element.textContent, "Simulation ×7 of ×10", "a refused label leaves the element as it was");

    const hostState = readSource("controlStudio", "webview", "threePageHostState.ts");
    assert.ok(hostState.includes('message.kind === "control-studio.target-label"') && hostState.includes("applyStudioTargetLabel(root, message)"),
      "the page's host listener routes the label message to its element");
  });

  test("the canvas asks with the simulator's latest speed words and draws the server's rows", async () => {
    announceSimulationSpeedRead({ runtimeId: SIMULATOR_RUNTIME_ID, simulated: true, configured: 10, achieved: 7,
      speedText: "×7 of ×10", speedBehind: true });
    const request = canvasTopologyRequest(await runtimeLifecycleService.snapshot());
    assert.strictEqual(request.simulator?.speed_text, "×7 of ×10",
      "the request carries the speed words the runtime gave, and the server words the Mode row (specification 35 B9.2)");

    // The node draws the server's state word and rows; the Rust test
    // the_simulator_names_its_speed_words_only_while_it_runs words them, and none on a stopped simulator.
    for (const health of ["connected", "stopped"]) {
      const fleet = simulatorFleet(health);
      const node = canvasGraph(fleet).hosts[0].runtimes[0];
      assert.strictEqual(node.stateWord, fleet.hosts[0].runtimes[0].stateWord, `the band shows the server's word (${health})`);
      assert.deepStrictEqual(node.summary, fleet.hosts[0].runtimes[0].summary, `the inspector shows the server's rows (${health})`);
    }
  });
});

/** The canvas's answer with the drawn simulator alone, `health` as the server words its lifecycle. */
function simulatorFleet(health: string): CanvasFleet {
  return {
    hosts: [
      {
        id: "host:this-computer",
        hostname: "This computer",
        label: "local computer",
        health: "connected",
        runtimeCount: 1,
        endpointCount: 0,
        reachabilityWord: "Reachable",
        reachabilityTone: "ok",
        look: "normal",
        kindLabel: "Computer",
        summary: [],
        hover: [],
        containers: [],
        runtimes: [
          {
            id: "runtime:local",
            name: "Simulator",
            mode: "simulate",
            health,
            detail: "",
            endpointCount: 0,
            endpoints: [],
            managed: false,
            attached: health === "connected",
            runTarget: true,
            identify: { enabled: false },
            controls: [],
            discovery: { ready: health === "connected" },
            stateWord: health === "connected" ? "Running" : "Stopped",
            statePill: {
              word: health === "connected" ? "Running" : "Stopped",
              tone: health === "connected" ? "ok" : "neutral",
              live: health === "connected",
            },
            look: "normal",
            summary: [
              { label: "State", value: health === "connected" ? "Running" : "Stopped", wide: false },
              { label: "Mode", value: health === "connected" ? "Simulation ×7 of ×10" : "Simulator", wide: false },
            ],
            hover: [],
          },
        ],
      },
    ],
    links: [],
    external: [],
    externalCount: 0,
    sharedCount: 0,
    summary: "1 host · 1 runtime · 0 endpoints",
    faults: [],
    addDraft: {
      name: "New device",
      role: "draft",
      health: "pending",
      detail: "Draft: configure and Apply",
      draft: true,
      stateWord: "DRAFT",
      hoverText: "Pending — Draft: configure and Apply",
      roleWord: "DRAFT",
      roleCaption: "Draft",
      hover: [
        { label: "Role", value: "DRAFT", wide: false },
        { label: "State", value: "Pending", wide: false },
        { label: "Detail", value: "Draft: configure and Apply", wide: false },
      ],
    },
  };
}
