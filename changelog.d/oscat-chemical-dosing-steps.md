### Fixed

- OSCAT example `chemical_dosing_command` doses once per press, not in every scan while held: its pump start
  is a one-scan pulse, its reject lamp lights only for a refused dose, and a refused dose no longer stays
  queued.
