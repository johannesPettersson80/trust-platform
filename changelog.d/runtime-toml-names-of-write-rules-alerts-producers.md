### Added

- In VS Code, an HMI write rule's `path`, an alert's `variable` and the OpenOT producers of
  `runtime.toml` now show the hover of what they name and go to its declaration (`F12`), and a rename
  in the program renames them (specification 25 §12.6). A name that names nothing is underlined: a
  write rule's `path` as a warning, ``Program instance `Main` has no variable `Sped`. The rule covers no
  point.``; a producer as an error, as the runtime would fault at its first scan. An alert's
  `variable` is underlined where the alert would never fire: where the historian records the value
  as text, where no `include` entry records it in `allowlist` mode, where it differs from the
  recorded name only in letter case, and where it names a structure or an array, whose values the
  historian names each on its own.
