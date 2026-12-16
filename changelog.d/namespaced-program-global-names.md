### Fixed

- In a configuration file, the name of a global that a program's `VAR_GLOBAL` declares inside a
  namespace, such as `Cell.Shared` for `PROGRAM Filler` in `NAMESPACE Cell`, is no longer underlined
  as a name of nothing, and Go to Definition on it leads to its declaration. The runtime
  names it so. `Shared` alone, which names no variable of the runtime, is now underlined.
