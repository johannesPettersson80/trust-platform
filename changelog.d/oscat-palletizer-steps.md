### Fixed

- The OSCAT example `robotic_palletizer_command_state` had no handshake with its robot: each job was done in the scan it
  started, and its program turned the robot on in every scan of a pick or a place; it counted every box as a pallet and
  exchanged the pallet after each; its fault state could never be left; and its programs set the cell up again in every
  scan, so it never got past its first pick. Both projects now give the robot a job number (`%QW2`) and a start, wait
  for its done (`RobotDone` at `%IX0.4`), and start the next job only once the robot has dropped that done; they place
  four boxes on a pallet and then run the pallet conveyor (`%QX0.2`) until the full pallet has left and an empty one is
  ready; a pick without vacuum has the pusher reject the box; and a robot fault holds until a reset (`%IX0.5`) with the
  robot healthy again. New multi-cycle tests play the robot, the infeed and the pallet conveyor through a full pallet,
  a missed pick and a robot fault, with every cycle from a simulation of the same scans.

### Changed

- The OSCAT example `robotic_palletizer_command_state` walks through both of its projects step by step, with the output
  of real test runs. The two short READMEs of its projects are gone.
