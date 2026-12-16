### Added

- The truST runtime runs as a WebAssembly module that a host drives: a browser page, Node.js, a
  co-simulation tool or a program with its own WebAssembly engine gives it a clock, storage, the
  control link and the process image through version 1 of the host interface (specification 44
  NX-19). Programs built with `trust-runtime build --target wasm32v1-none` install on it over the
  control link as on a chip. See Run truST In A WebAssembly Host in the hardware guide.
