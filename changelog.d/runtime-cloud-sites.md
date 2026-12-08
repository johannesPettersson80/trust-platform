### Added

- `[runtime.cloud] site` names a runtime's site: runtimes of the same site are named by resource name, others
  as `<site>/<resource>` (`site-b/runtime_b`), in discovery, the Runtime Cloud state, actions and the WAN
  allowlist, whose `site-b/*` rules could never match before.

### Changed

- Whether a Runtime Cloud target is cross-site follows the runtime's own site, not the actor's SPIFFE site.
