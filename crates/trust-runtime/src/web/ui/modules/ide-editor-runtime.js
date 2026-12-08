async function loadEditorModules() {
  try {
    const module = await import("/ide/assets/ide-monaco.20260215.js");
    ({monaco} = module);
    ({ensureStyleInjected} = module);
    ensureStyleInjected();
    configureMonacoLanguageSupport();
    startCompletion = () => {
      if (!state.editorView) {
        return;
      }
      state.editorView.focus();
      state.editorView.trigger("keyboard", "editor.action.triggerSuggest", {});
    };
    return true;
  } catch (error) {
    const message = String(error?.message || error);
    const hint = "Monaco assets could not be loaded from /ide/assets. Rebuild frontend bundle and refresh.";
    setStatus(hint);
    showStartFailure(`${hint}\nEditor modules failed to load: ${message}`);
    updateSaveBadge("err", "assets");
    return false;
  }
}

async function initWasmAnalysis() {
  try {
    const { TrustWasmAnalysisClient } = await import("/ide/wasm/analysis-client.js");
    wasmClient = new TrustWasmAnalysisClient({
      workerUrl: "/ide/wasm/worker.js",
      defaultTimeoutMs: 2000,
    });
    wasmClient.onStatus((status) => {
      console.log("[IDE] WASM status:", status.type, status);
      if (status.type === "fatal") {
        console.error("[IDE] WASM fatal:", status.error);
      } else if (status.type === "restarting") {
        bumpTelemetry("worker_restarts");
      }
    });
    await wasmClient.ready();
    console.log("[IDE] WASM analysis client ready");
    return true;
  } catch (error) {
    // Only Rename symbol needs the browser engine (checklist G505b); the command says so itself.
    console.warn("[IDE] WASM analysis init failed:", error);
    wasmClient = null;
    return false;
  }
}
