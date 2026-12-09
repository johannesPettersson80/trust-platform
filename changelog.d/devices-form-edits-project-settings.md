### Fixed

- The Devices & Connections inspector's form of a connection now shows and edits the settings that
  the project's files hold, not the ones that the running runtime reports. While a runtime deployed
  from another folder ran other settings, a **Save** of one changed field wrote the runtime's values
  of every other field into the project's files, over the project's changes not yet deployed,
  without a word. The form now says so above its fields while the running runtime runs other
  settings: **Save** writes the form into the project's files, and **Apply to running runtime**
  applies it to the running runtime (specification 25 §5.9).
