### Fixed

- Devices & Connections' OPC UA server form proposed `expose = ["global.*"]`, which matches nothing; it now
  proposes no pattern, which publishes every variable up to Max nodes, and the summary reads `Every variable,
  at most 128 nodes` instead of `None`. Its patterns are named `Published variables`.
