### Fixed

- The HMI Builder's check of a method command, which the editor and `trust-runtime hmi check`
  run, refuses a fixed text that is longer than its input's declared `STRING[n]` or `WSTRING[n]`,
  with the runtime's own message. Before, the editor passed it, and the runtime refused the
  command when it was sent.
