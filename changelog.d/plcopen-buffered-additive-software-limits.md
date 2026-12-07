### Fixed

- A buffered `MC_MoveAdditive` now stays inside the axis's enabled software limits when it starts
  after the move ahead of it, as every other position command does. It went to its unclamped
  target before, past the limit.
