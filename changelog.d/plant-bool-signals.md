### Fixed

- A plant in `simulation.toml` takes a `BOOL` program variable named by its path, such as a pump's
  `Main.PumpOn`, as it takes a `BOOL` at an address: a command reads as 0 or 1, and a feedback
  target takes 0 as `FALSE` and 1 as `TRUE`, any other value faulting the plant. Before, the plant
  faulted at its first publish on such a variable, and the editor underlined it, while `%QX0.0`
  worked.
