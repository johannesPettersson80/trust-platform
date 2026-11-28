### Fixed

- PLCopen Motion: a motion block whose command was aborted while the kernel's three records of aborted commands
  were full no longer stays Busy for ever. It finds its command neither active nor queued and ends it as a record
  would: with `Error` and the axis error when an abort by a power off or ErrorStop carried one, and with
  `CommandAborted` otherwise (a queued parameter write with `Error`). The records filled up when blocks whose
  commands were aborted were not called again, for example in an unused branch of a `CASE`, and with every
  re-trigger of a block whose previous command was still queued; a re-trigger now frees that record.
- PLCopen Motion: after a buffered move was refused because the queue was full, the same block reported its next
  move as refused too, though the kernel had accepted it and ran it with no block to own it; each request now
  answers for itself.
