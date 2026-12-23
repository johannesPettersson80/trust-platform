### Fixed

- A stop or a fault gives a device whose `Comm.Link` has `Enable` FALSE the outputs that it took last, with
  the values of `[[io.safe_state]]` over them. It got the outputs that the program had set while the link was
  off, so that a stop could start a pump behind it.
- A link that a `Comm.Link` switched off is on again once an online change has removed the last such block.
  It stayed off until the next start.
