### Fixed

- The filling line example (`examples/filling_line`) no longer keeps filling after Start is released. Start now
  seals the line in until Stop, and the level decides the valves and the pump while the line runs. Before, the
  controller kept its last mode while neither command was on, so the fill valve stayed open and the pump ran at any
  level. Its program now drives the valves and the pump through the interfaces `IValve` and `IPump` that the example
  declares, which it never used, and its README teaches the example step by step from the command line.
