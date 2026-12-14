### Fixed

- Saving, disabling or removing an ADS or OPC UA client connection in Devices & Connections now
  changes `runtime.toml` and the connection's sidecar file together or not at all, as specification
  11 requires. Each file is written beside its target and synced, and only then renamed into place;
  when any step fails, every file is put back as it was, with its permissions. Before, `runtime.toml`
  was written first, so a sidecar that could not be written or removed left a `runtime.toml` that
  named a missing or stale sidecar. The other protocols that `runtime.toml` holds are written the
  same way, so a stop while saving them no longer leaves a partly written file.
- Removing the ADS protocol now also removes its sidecar (`ads.toml` by default), as specification
  11 says and as removing the OPC UA client already did.
- A sidecar path that names the project's `runtime.toml`, in any letter case or through a link, is
  refused on `config_path`. Before, a Save wrote the sidecar's text into `runtime.toml`, and a
  Remove of the OPC UA client removed `runtime.toml` itself. A Remove now removes the sidecar that
  `runtime.toml` names, whatever path the request gives, and succeeds when the sidecar's folder is
  gone too.
