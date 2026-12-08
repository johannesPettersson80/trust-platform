### Fixed

- The Web IDE's Settings and Hardware tabs no longer replace `io.toml` with a default when they
  could not read it, as when the runtime was busy: a save of the I/O configuration names the revision
  of `io.toml` that was read, and the runtime refuses one that names none or a stale one, so the
  other drivers and the safe state stay (specification 11, I/O configuration routes).
- After a save of the I/O configuration that failed or got no answer, Settings reads the
  configuration again before its next save instead of sending the old one again, and Hardware shows
  what is stored. After Hardware saves `io.toml`, Settings shows what is stored when it is next
  opened, and its next save keeps Hardware's change.
- The standalone IDE no longer gives the revision of an empty `io.toml` for one that it cannot read,
  and a stale save that carries a redacted password is refused as a conflict (409), not as an invalid
  configuration.

### Changed

- `POST /api/ide/io/config` and `POST /api/config-ui/io/config` require `expected_revision`, the
  `revision` that `GET /api/ide/io/config` or `GET /api/config-ui/io/config` gave, and a save through
  the Web IDE's route answers with the revision that it wrote. `POST /api/io/config` is unchanged.
