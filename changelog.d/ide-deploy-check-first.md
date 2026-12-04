### Added

- `POST /api/deploy/check` checks a deployment as `POST /api/deploy` would take it while the runtime's program is
  stopped, in any state of the runtime, and writes nothing: its answer is `{"ok": true}` or the refusal that the
  deployment would get.
