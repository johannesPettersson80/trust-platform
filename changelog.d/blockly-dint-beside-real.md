### Fixed

- Blockly: arithmetic or a comparison of a `DINT` variable with a `REAL` value converts the `DINT`
  (`DINT_TO_REAL(count) * REAL#1.5`), so the generated Structured Text compiles; before, the build refused it, as
  only `SINT` and `INT` widen to a `REAL` without a conversion.
