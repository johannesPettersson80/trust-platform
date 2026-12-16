### Added

- A host for the WebAssembly runtime in JavaScript, `crates/trust-platform-wasm/js`: `trust-host.mjs` hosts the
  runtime in a browser worker, Node.js, Deno or Bun, and `trust-node.mjs` runs it as a device on this computer under
  Node.js, with its storage in a folder and its control link on the standard streams, a local socket or TCP, so that
  VS Code and `trust-runtime ctl` install, run and debug programs on it as on any runtime. A host refuses a runtime
  that implements another version of the host interface, with both versions in the message.
