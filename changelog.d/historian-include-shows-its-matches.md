### Added

- In VS Code, hovering an `include` entry of `[runtime.observability]` in `runtime.toml` lists the
  names that the historian records for it: hovering `"Main.Timer.*"` shows **Matches 4 of the 40
  variables that the historian can record**, then `Main.Timer.ET`, `Main.Timer.IN`, `Main.Timer.PT`
  and `Main.Timer.Q`. The names are each value that the historian records, a structure's and a
  function block's members and an array's elements among them, named as the historian names them
  (specification 25 §12.6). In `allowlist` mode an entry that records
  nothing is underlined as a warning, such as ``No variable that the historian can record matches
  `Main.Lvl*`: the historian records nothing for it.``; in `all` mode, the default, the hover says
  that the historian records every variable, as `include` then chooses nothing.
