### Fixed

- PLCopen Motion: a block whose command was aborted while the kernel's abort records were full no longer stays
  Busy for ever, and a re-trigger frees its queued command's record.
- After a buffered move was refused for a full queue, the block's next accepted move is no longer reported as
  refused.
