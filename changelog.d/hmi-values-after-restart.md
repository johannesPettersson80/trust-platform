### Fixed

- After the program was stopped and started again, as `ctl shutdown`, `ctl restart` and every deployment do,
  the web HMI at `/hmi` got no new values until the runtime's process restarted. The reloaded program now
  serves the screens, also after a failed start.
