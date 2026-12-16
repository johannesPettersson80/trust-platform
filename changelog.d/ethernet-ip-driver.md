### Added

- An EtherNet/IP driver for Logix controllers, ControlLogix and CompactLogix (specification 50).
  `enip.toml`, switched on by `[runtime.enip]` in `runtime.toml`, lists connections and their
  points: each point binds a global of the program to a tag of the controller, which the runtime
  reads or writes every `cycle_ms`, with a `<var>_quality` global that says whether the value is
  `Good`, `Stale` or in `Error`. A connection that fails connects again by itself, and its link
  shows in `Comm.Link` as `enip:<name>`.
- `Comm.EnipMessage`, a message block that reads or writes one tag with an explicit EtherNet/IP
  message, as the `MSG` instruction of a Logix program does. A rising edge of `Execute` starts the
  message, `Data` carries the tag's bytes, and `Busy`, `Done`, `Error`, `ErrorID` and `LastError`
  say how it came out, with the controller's CIP status in `Status` and `ExtStatus`. The host must
  be in `[runtime.sockets] connect`.
- Each failure has a named cause, `Comm.EnipError`, with the text and what to check: an empty
  slot (`RouteFailed`), a tag the controller does not have (`TagNotFound`), a variable of another
  type than the tag (`TypeMismatch`), a session the device refuses, a reply that does not come.
  A message whose worker thread stopped fails with `Other` and does not stay `Busy`. The runtime
  records the sessions and the failures of each connection and block as events of type `enip`,
  which `trust-runtime ctl events` shows: an event of a kind at once, then the repeats of the next
  minute counted in `repeats`, as for every link, so that a controller that is switched off does
  not fill the history. Each point counts its own failures, and a runtime that shuts down records
  what its connections counted and the end of their sessions.
- A recording of cycles, on demand or the flight recorder's, keeps what the EtherNet/IP driver
  writes into the program: the outputs of each `Comm.EnipMessage` that change, the bytes a read
  puts into `Data`, and the values and qualities of a cyclic point's globals. A replay writes them
  back at their cycles and needs no controller.
- The `trust-enip` crate holds the protocol: the encapsulation, the CIP Unconnected Send through the
  backplane and the Logix tag services, checked frame by frame against the specification.
