### Added

- A project with Rust POUs now builds for the WebAssembly runtime (`trust-runtime build --target
  wasm32v1-none`), as for every other target: the crate compiles into the program's WebAssembly
  module, and the build refuses the same Rust there as on a CPU (a panic, a `static` that changes,
  a recursion), naming the POU or the `static`.
