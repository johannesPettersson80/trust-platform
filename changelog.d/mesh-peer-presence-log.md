### Added

- The runtime logs mesh peers that come, go or stay away: `mesh_peer_joined`, `mesh_peer_left`, and 5 s after
  the start `mesh_peer_missing` for each peer that a subscription waits for, with what to check. Such a
  subscription received nothing and logged nothing.
