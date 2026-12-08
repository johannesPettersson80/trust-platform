### Fixed

- An HMI command or alarm action whose execution failed inside the runtime answers unknown instead of staying
  pending until a restart, and no longer counts among the user's open commands.
