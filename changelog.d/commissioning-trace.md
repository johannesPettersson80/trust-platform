### Added

- The example `room_heating` keeps a commissioning trace, `traces/commissioning.trusttrace`, and a machine
  test that replays it on Linux, macOS and Windows. The guide "Machine Tests" shows how to record, replay
  (`trust-dev replay` or `cargo test`) and read a difference.

### Fixed

- A machine test that fails on a trust-sim error prints the message, a failed build's messages and a replay's
  report line by line instead of escaped on one line.
