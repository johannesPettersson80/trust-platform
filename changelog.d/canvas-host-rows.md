### Changed

- Devices & Connections canvas: a computer's, a container's and a shared or external system's inspector now shows the
  panel's rows and names its kind as the panel does (`Computer` or `Chip`, `Container`, `Shared system` or `External
  system`). A computer adds its host name and system and counts its `Connections`; a computer that is a chip is headed
  with the chip's model and address. A container counts its runtimes and shows its restart policy, limits and mounts
  when reported. A system shows the protocols that reach it or its address and users, its state, when its far end was
  last seen and its response time, and its scope. A system's name and what it presents come from the same rules as in
  the panel.

### Fixed

- Devices & Connections canvas: a runtime's state is drawn in the tone the panel gives it, so a runtime whose program
  is stopped or paused no longer shows a green, pulsing dot beside its word; only a running runtime is green and pulses,
  and a state that nothing proves is drawn dashed. A computer's reachability is drawn in the panel's tone too.
