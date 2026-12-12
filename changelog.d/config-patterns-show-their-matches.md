### Added

- In VS Code, hovering a glob pattern of `runtime.toml` that chooses what a server publishes lists
  the names that it matches: `expose` in `[runtime.opcua]`, and `expose` and `writable` in
  `[runtime.ads_server]` (specification 25 §12.6). The hover says how many names the pattern
  matches of those that its server can publish, such as **Matches 3 of the 12 variables that the
  OPC UA server can publish**, then lists them as the server names them, at most 20. A pattern that
  matches nothing is underlined as a warning, such as ``No variable that the OPC UA server can
  publish matches `Main.Spd*`: the server publishes nothing for it.``, and where a name differs
  from the pattern only in letter case, the message names it. The names follow the servers' own
  rules, and the list and the underline follow the program's sources as they are typed.
