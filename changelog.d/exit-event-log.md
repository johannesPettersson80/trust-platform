### Fixed

- The runtime logs the events of its stop, `runtime_safe_state_applied` among them, before it ends after
  `shutdown --exit`, SIGINT or SIGTERM. Before, its event log ran on a thread that the exit did not wait for, so the
  last events could be missing from the log.
