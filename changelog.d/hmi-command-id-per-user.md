### Fixed

- An HMI command or alarm action whose id another user had sent in the last ten minutes is now executed. Before, it
  was not executed and its sender got the other user's answer, so an API client that numbers its own ids could be told
  `applied` while nothing was written. A command id now belongs to the user who sends it, as it already did for method
  commands.
- A method command refused because its id had been used for another command, or because its user already had 64 open
  commands, is now recorded in the audit log, as every other refused command is.

### Changed

- A user's command id used again within ten minutes for a different command is now refused ("this command id was
  already used for another command"); before, it got the first command's answer. A command refused by its checks
  (permission, limits, interlock) leaves no record, so sending it again with the same id checks it again.
