### Fixed

- Variables that lie at one address, or a word and one of its bits, share what the program writes at once
  (specification 44 §7.7). Each kept a value of its own until the scan ended, and then the one declared
  last gave the address its value: what the program had written through the others was lost.
- A write at an address, from a tool or a screen, changes only its own bits in the variables there. A
  write of one bit gave a variable of the whole byte or word the bits that the image held before.
- A variable that a function block or a class declares at an address lies there in every instance
  (specification 03 §5). Until now it did only where the instance was a variable of a program, or of a
  block there: in a global, an array, a structure, a block's array and a derived block the build left the
  address out without a word, and the output stayed off. The same holds for a structure's component at an
  address and for a variable of a function, a method, `VAR_TEMP` or `VAR_STAT`.
- A `VAR_CONFIG` entry completes the address (`AT %Q*`) of a function block or a program that stands in
  another file than the configuration. Such a project was refused with "direct address '%Q*' requires
  VAR_CONFIG mapping".
- A `VAR_CONFIG` entry may begin with a global that a program declares in `VAR_EXTERNAL`. It was refused
  with "VAR_CONFIG target '…' cannot be resolved".
- The list of the inputs and outputs names an address by the variable that is declared there, such as
  `P1.Lamps[2].Lit`, and shows it as that variable's type. It named the program's variable that holds the
  block, and showed a number as raw bits.
- An HMI marks only the values at a silent device's inputs as old, not every value of the function block
  that holds such an input.
- A crate whose Rust function block holds a Structured Text block builds also when no program has an
  instance of the Rust block.

### Changed

- The build refuses an address that could have no effect: in `VAR_EXTERNAL`, `VAR_IN_OUT` and the inputs
  and outputs of functions and methods, and on an instance that lasts no longer than a call. It also names
  each instance whose incomplete address no `VAR_CONFIG` entry completes. All of these were built, and the
  variable reached no input or output.
- A function block of which the program has no instance, one of a library for example, needs no
  `VAR_CONFIG` entry for its incomplete addresses.
- The interface between a compiled program and the runtime is version 12. Build the project again with
  this release.
