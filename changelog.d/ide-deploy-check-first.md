### Added

- `POST /api/deploy/check` checks a deployment as `POST /api/deploy` would take it while the runtime's program is
  stopped, in any state of the runtime, and writes nothing: its answer is `{"ok": true}` or the refusal that the
  deployment would get.

### Fixed

- Deploy in the web IDE now has the runtime check the deployment before it stops the runtime's program, so a
  deployment that the runtime refuses, such as an unsigned program under a signature policy, or a runtime without a
  project folder, ends with the refusal while the program keeps running. Before, the refusal came after the stop,
  and the program that ran was started again warm, so its values that are not RETAIN were reset. A runtime of an
  earlier release, which has no check, is named so in the task's output.
- Deploy in the web IDE waits at most 10 seconds for the program to stop and for the new one to run, however slowly
  the runtime answers. Before, it asked 100 times, so a runtime that took 5 seconds for each answer held the
  deployment for minutes.
