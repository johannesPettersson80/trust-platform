### Changed

- Start in Devices & Connections, for a runtime that the extension does not launch and that stays
  reachable after Stop, starts the program warm: the RETAIN variables keep the values they had when
  the program stopped, as after a power cycle, and every other variable takes its initial value
  (specification 25 §5.1). Before, Start was a cold start, so a Stop and a Start reset the RETAIN
  variables while a power cycle kept them.
