### Fixed

- A stop or a fault gives a device whose `Comm.Link` has `Enable` FALSE the outputs that it took last, with
  the values of `[[io.safe_state]]` over them. It got the outputs that the program had set while the link was
  off, so that a stop could start a pump behind it.
- A link that a `Comm.Link` switched off is on again once an online change has removed the last such block.
  It stayed off until the next start.
- `Enable` of a `Comm.Link` counts before the drivers read their inputs. The first cycle after a link was
  switched on again wrote outputs worked out from the old inputs, and the first cycle after it was switched
  off still read the device.
