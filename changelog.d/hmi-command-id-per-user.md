### Fixed

- An HMI command or alarm action whose id another user had sent in the last ten minutes is now executed. Before, it
  was not executed and its sender got the other user's answer, so an API client that numbers its own ids could be told
  `applied` while nothing was written. A command id now belongs to the user who sends it, as it already did for method
  commands.
- A method command is now executed at most once for its ten minutes however many commands its user sends meanwhile.
  Before, a user's 65th command made room by forgetting the oldest answered one, so a late retry of that command was
  executed again.
- A method command refused because its id had been used for another command, or because its user already had 64 open
  commands, is now recorded in the audit log, as every other refused command is.

### Changed

- A user's command id used again within ten minutes for a different command is now refused ("this command id was
  already used for another command"); before, it got the first command's answer. A command refused by its checks
  (permission, limits, interlock) leaves no record, so sending it again with the same id checks it again.
- A user can have 4,096 commands of the last ten minutes remembered, at most 64 of them still open; a further command
  is refused with the reason until the oldest are ten minutes old. Operators do not reach this: it is about seven
  commands a second for ten minutes.
