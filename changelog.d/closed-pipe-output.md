### Fixed

- `trust-runtime` and `trust-dev` commands, `trust-runtime completions` among them, no longer panic with
  "failed printing to stdout: Broken pipe" when their reader stops early, as `| head -1` does. The rest of the
  output is dropped and the command ends as it would; a running runtime keeps running.
