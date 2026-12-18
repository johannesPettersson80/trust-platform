### Fixed

- Debug, Download, the `trust-runtime ui` console, the fleet's start, status and stop, and
  trust-dev's agent commands now reach a runtime at a `tls://` endpoint, such as one installed over
  SSH, through truST's one control client (specification 11, 6.8.0b). The debugger no longer refuses
  a `tls://` endpoint, and a runtime given by its computer's name is reached as `trust-runtime ctl`
  reaches it. Each tool trusts the runtime's certificate by the sum that truST's known runtimes or
  the project's endpoint file record, so no sum is typed.
- `trust-runtime ctl` waits as long for the reply to an online change over a `tls://` endpoint, a
  chip's serial port or a computer elsewhere as it does on a runtime's socket on this computer, 190
  seconds; it gave up after 5.
- A tool given a runtime's own `tls://0.0.0.0` or `tls://[::]` endpoint, such as the console that a
  runtime starts, reaches it at loopback, also on Windows, and trusts it by the sum recorded for the
  loopback endpoint.
- HMI deploy to a runtime reached at a `tls://` endpoint whose web server listens on every interface
  goes to that runtime's computer; it went to this computer.
- A fleet stop no longer takes a `tls://` runtime whose TLS handshake does not finish for a stopped
  one; it asks again.
