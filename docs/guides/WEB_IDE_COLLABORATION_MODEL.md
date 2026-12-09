# Web IDE Collaboration Model (Phase 1)

Scope date: 2026-02-15

Purpose:

- Define the collaboration/presence contract for browser IDE rollout.

## Phase 1 Decision

Live multi-user cursor/presence is explicitly out of scope for first production release.

Rationale:

- Prioritize single-user reliability for diagnostics/hover/completion and conflict-safe edits.
- Keep authoring safety boundaries clear while API/session hardening matures.

## Current Contract

- Concurrent write conflicts are enforced with optimistic version checks (`expected_version`).
- A write names the version of the file that it read, or `expected_version: null` when it found no file:
  the write then creates the file, and what is there makes it a conflict. A create never writes over a
  file. A write with `null` takes no save id: after a create that got no answer, read the file.
- Session tokens gate IDE operations (`X-Trust-Ide-Session`).
- Presence model endpoint advertises out-of-scope status:
  - `GET /api/ide/presence-model`
  - response mode: `out_of_scope_phase_1`
- A save of the I/O configuration names the revision of `io.toml` that it read
  (`expected_revision`, the SHA-256 of the stored text, which `GET /api/ide/io/config` gives as
  `revision`). A save that names none or a stale one is refused, so a Settings or Hardware tab that
  could not read `io.toml` never replaces it. A change of a module's field on Hardware's canvas is
  an edit of that value of the module's driver (`POST /api/ide/io/edit`, and in the standalone IDE
  `POST /api/config-ui/io/edit`), made at the same revision: every other line of `io.toml`, its
  comments among them, stays as written. After a save that failed or got no answer, Settings
  reads `io.toml` again before its next save, and Hardware shows what is stored. After Hardware
  saves `io.toml`, Settings reads it again before it is next shown.

## Phase 2 Target (Planned)

- Optional live presence channels:
  - active user list
  - per-file active editor list
  - cursor/range snapshots (coarse, throttled)
- Non-blocking hints only (presence does not alter write authority).
- No write bypass of existing optimistic concurrency model.

## Acceptance Boundary

A Phase 1 implementation is complete when:

- single-user authoring flow is stable,
- draft/autosave/reconnect behavior is reliable,
- conflict semantics are deterministic,
- and presence status is documented as deferred.
