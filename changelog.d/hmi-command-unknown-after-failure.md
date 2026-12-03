### Fixed

- An HMI command or alarm action whose execution failed inside the runtime no longer stays pending until the runtime
  restarts. It answers unknown, so a retry with its command id gets unknown, and the user's open commands, at most
  64, no longer count it.
