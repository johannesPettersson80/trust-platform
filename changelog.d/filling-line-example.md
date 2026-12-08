### Fixed

- The filling line example (`examples/filling_line`) no longer keeps filling after Start is released: Start
  seals the line in until Stop, and the level decides the valves and the pump. Its program uses its interfaces
  `IValve` and `IPump`, and its README teaches it step by step.
