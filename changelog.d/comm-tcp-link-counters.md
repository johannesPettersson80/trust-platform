### Added

- Devices & Connections shows the counters of a socket block's link under its latest error: its
  connections, its failures, the bytes its connections carried each way, and when bytes last went
  each way, in UTC. They count from the program's start; when the program stops they take in what
  the connections did until the stop closed them, as the traffic does, and then stay. The fleet
  topology gives them in the block's `live` payload (specification 49 §8 item 7).
