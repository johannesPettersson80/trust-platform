### Fixed

- The OPC UA client keeps its key pair and the server certificates that it trusts in the project's
  `security/opcua/client-connections/` folder, beside the project's other runtime files, instead of
  the system's temporary folder, which a restart may empty. A restart, a deployment and a rollback
  now keep the client's identity and the servers that it trusts. The folder holds a `.gitignore` of
  `*`, so that git never takes the client's private key. Every session of the client, for a
  connection, a connection test, browsing, or a one-shot read or write, presents the one application
  URI `urn:trust:runtime:opcua:client`, which its certificate names; before, these sessions
  presented four different URIs with one certificate, which a server may refuse. After the upgrade,
  each server must trust the client's new certificate once. A store that
  `TRUST_RUNTIME_OPCUA_CLIENT_PKI_DIR` names keeps its certificate, and every session presents the
  application URI that an earlier truST put in it, so that the servers that trust it keep accepting
  the client. `trust-runtime comm opcua-trust` takes
  `--project`, and the VS Code command Clear Trusted OPC UA Server Certificates acts on the store of
  the active file's runtime project (specification 11). Browsing in Devices & Connections uses that
  runtime project too, also when the project keeps its files in a `bundle` folder; before, it used
  the first workspace folder.
