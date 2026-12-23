# Automated Docs Captures

This directory is the source of truth for automated screenshot generation used by
the public docs.

## Capture classes

- Browser product surfaces: Playwright against live truST browser endpoints such
  as `/ide`.
- Compiled WASM analysis: the Rust analysis package running in a real browser
  worker, with document edits, diagnostics and recovery screenshots.
- Terminal captures: VHS tapes rendered to checked-in GIFs for CLI/runtime
  workflows that should show exact shell output.
- VS Code browser surfaces: Playwright against `code-server` with the real
  truST extension installed from a locally packaged VSIX.
- Native desktop VS Code: use the existing Wayland/X11 scripts only when the
  capture genuinely depends on native desktop debugger chrome or OS dialogs.

The code-server lane captures command-palette proof for the current public
`truST` commands and the editor pictures of "Program In VS Code" (highlighting,
hover, completion, an IEC rule in the Problems panel and a rename across files)
in a copy of the shipped project `examples/filling_line`
(`vscode/editor-language.spec.mjs`). Runtime
lifecycle, Live Values, and test execution remain on their dedicated product
surfaces rather than leaking into the palette.

How a device is added in Devices & Connections, the Add window and the form of a
Modbus device of "Add A Device", is captured on a copy of the shipped project
`examples/memory_marker_counter` (`vscode/devices-add.spec.mjs`). The two
pictures of "Devices & Connections" show other computers and devices, which this
lane does not have: they are taken in desktop VS Code in an isolated test
network and replaced by hand.

The pictures of "Create A New Project", the truST view of a window without a
folder and the project that `+ Create project` makes in it, are captured by
`vscode/create-project.spec.mjs`.

Compile and Start of "Run & Compile" run in a copy of
`examples/memory_marker_counter` (`vscode/run-compile.spec.mjs`), with the
toolchain that `TRUST_TOOLCHAIN` names.

## Current entry points

```bash
./scripts/captures/run-playwright-captures.sh browser
./scripts/captures/run-playwright-captures.sh vscode
./scripts/captures/run-terminal-captures.sh
```

For the compiled WASM composition, first run
`scripts/build_browser_analysis_wasm_spike.sh`, then
`npm --prefix scripts/captures run capture:wasm`. This lane writes its screenshots
to Playwright's test output directory; it does not replace native Rust semantic
tests or the product-surface captures.

These commands write checked-in assets directly to:

- `docs/public/assets/images/browser/`
- `docs/public/assets/images/terminal/`
- `docs/public/assets/images/vscode/`

## Local prerequisites

- `cargo` with locally built binaries under `target/debug/`
- `docker` for the terminal and `code-server` capture paths
- `cross` (`cargo install cross --version 0.2.5 --locked`) for the terminal and
  `code-server` captures: `build-container-programs.sh` builds their programs in
  it for `x86_64-unknown-linux-gnu`, so that the programs start in the `vhs` and
  `code-server` images (an x86-64 Linux computer runs them)
- Node 24.21.0 (the pinned project build baseline)
- `npm --prefix scripts/captures ci`
- `npm --prefix editors/vscode ci && npm --prefix editors/vscode run compile` for
  the VS Code capture path

## CI shape

- Browser captures run on GitHub-hosted Linux runners with Playwright.
- Terminal captures run on GitHub-hosted Linux runners with `vhs` inside its
  published container image, a Debian stable system. The programs they show are
  built in `cross`, as the release's Linux packages are, and each one starts
  once in the image before the tapes run: a program built on the runner needs
  the runner's newer glibc and showed only the loader's error.
- VS Code captures run on GitHub-hosted Linux runners with Playwright plus a
  disposable `code-server` Docker container, also a Debian stable system. Its
  user settings name `target/debug/trust-lsp` and `target/debug/trust-runtime`
  for every folder a capture opens, and the container sees the `cross` build
  there; the language server starts once in the image before `code-server` does.
- The checked-in completeness contract lives in
  `docs/public/assets/capture-inventory.json`.
- That inventory only enforces the subset of captures that are currently
  automated. A green check there means "automated assets are present," not
  "the docs screenshot backlog is complete."
