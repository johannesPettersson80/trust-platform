### Fixed

- An HMI command or alarm action id belongs to the user who sends it, so a command whose id another user sent
  in the last ten minutes is executed instead of getting that user's answer, which could report `applied`
  while nothing was written.
- A method command is executed at most once in its ten minutes, and a refused method command is recorded in
  the audit log like other refusals.

### Changed

- An id used again within ten minutes for a different command is refused ("this command id was already used
  for another command"), and a command refused by its checks leaves no record, so a retry is checked again. A
  user can have 4,096 commands remembered and 64 open.
