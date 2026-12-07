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

