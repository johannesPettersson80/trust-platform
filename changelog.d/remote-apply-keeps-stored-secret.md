### Fixed

- In Devices & Connections, **Apply to running runtime** now works for a connection whose password the project
  stores, such as an MQTT connection's, at a runtime on another computer reached over plain TCP: the form's masked
  password keeps the stored one there, and no secret travels. Before, the editor and the runtime both refused the
  masked password as a secret. A password typed into the form is still never sent over plain TCP.
