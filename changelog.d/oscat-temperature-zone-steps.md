### Fixed

- The OSCAT example `temperature_zone_composition` held both zones' PID controllers in manual, the OOP version
  forcing manual in every `Update`, and computed its alarm beside a hysteresis switch whose result it ignored; the
  classic version raised a high alarm where the OOP one checked a window. Both now control two simulated climate
  cabinets in automatic and alarm outside 5 to 30 C; new multi-cycle tests bring the zones to 23 and 22 C, at 53.3
  and 46.7 % of heat, and a cabinet at 3 C raises the frost alarm until it is warm.

### Changed

- The OSCAT example `temperature_zone_composition` walks through both of its projects step by step, with the output
  of real test runs. The two short READMEs of its projects are gone.
