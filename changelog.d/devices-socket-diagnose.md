### Added

- Devices & Connections diagnoses a `Comm.TcpClient` or `Comm.TcpServer`: its inspector's
  `Diagnose` tests the block's link step by step, as `trust-runtime ctl diagnose` does, and shows
  in the drawer each step with its name, `ok` or `failed`, its time and its result, then the
  sentence that names the cause (specification 25 §5.13, specification 49 §8 item 4).
  `Diagnose again` tests once more. The block's runtime answers with the token stored for it, which
  needs the Engineer role; a refusal, or a runtime that cannot be reached, shows in the drawer in
  place of the steps.
