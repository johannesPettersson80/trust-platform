### Fixed

- The Web IDE's Settings and Hardware tabs no longer replace `io.toml` with a default when they could not read
  it: a save names the revision it read, and the runtime refuses a missing or stale one, so the other drivers
  and the safe state stay. After a failed save Settings reads again, and after a Hardware save it shows what
  is stored.
- The standalone IDE no longer gives an unreadable `io.toml` the revision of an empty one, and refuses a stale
  save that carries a redacted password as a conflict (409).

### Changed

- `POST /api/ide/io/config` and `POST /api/config-ui/io/config` require `expected_revision`, from their `GET`,
  and the Web IDE's route answers the revision it wrote. `POST /api/io/config` is unchanged.
