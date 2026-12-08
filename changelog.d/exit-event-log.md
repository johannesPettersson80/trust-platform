### Fixed

- The runtime logs the events of its stop, `runtime_safe_state_applied` among them, before it ends after
  `shutdown --exit`, SIGINT or SIGTERM; the last events could be missing.
