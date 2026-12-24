### Fixed

- A project whose Rust POUs hold two or more constant tables builds for the WebAssembly target too.
  Before, the build refused it with "the `static` .data changes", although nothing in it changes. A
  `static` that does change is now refused with its own name there also beside such tables.
