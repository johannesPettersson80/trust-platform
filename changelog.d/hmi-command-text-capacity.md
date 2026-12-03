### Fixed

- The HMI Builder's check of a method command, which the editor and `trust-runtime hmi check`
  run, refuses a fixed text that is longer than its input's declared `STRING[n]` or `WSTRING[n]`,
  with the runtime's own message. Before, the editor passed it, and the runtime refused the
  command when it was sent.
- The same check refuses a method command whose method takes a function block instance or an
  `ARRAY[*]`, with "HMI methods accept only input parameters", as the runtime does. Before, the
  editor and `hmi check` passed it, and the runtime refused the command when it was sent.
