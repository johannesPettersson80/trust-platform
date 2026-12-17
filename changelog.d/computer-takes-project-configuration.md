### Changed

- A program that you download to a computer, such as one that truST was installed on over SSH, now
  brings its project's configuration with it, as CODESYS and TwinCAT do: the computer's
  `runtime.toml` takes the project's resource name, cycle interval, tasks, debug and start-paused
  settings, log level, event capacity, retain mode and save interval, watchdog, fault policy and
  flight recorder, and its `io.toml` takes the project's I/O drivers with their parameters and its
  safe state. The computer keeps everything else: its control endpoint and token, TLS, web,
  discovery and mesh settings, its retain file and its comments. The files are written with the
  program and brought back by a rollback, and a file that already holds the project's values is not
  rewritten. A program that declares a resource other than the computer's therefore runs after the
  next `restart` instead of being refused (specification 34 §11.2).
