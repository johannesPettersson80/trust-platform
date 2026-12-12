### Fixed

- `trust-dev replay` of a program with `Comm.Link` blocks filled them from the replaying computer's
  own links instead of those the machine ran, so a program that reads its links' state replayed with
  differences it never had. A cycle trace now keeps each output of the blocks whose value changed, and a replay
  writes them back and fills no block itself (specification 42 §4 item 10).
