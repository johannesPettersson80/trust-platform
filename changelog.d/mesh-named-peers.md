### Security

- A runtime's mesh links only to the peers that its `[runtime.mesh] connect` names and to runtimes that
  connect to its `listen` endpoint. It joined every mesh that answered its multicast and every peer that a
  linked peer knew, so without `auth_token` any runtime on the network could read and write the shared values.
  Name each peer in `connect` on one side; the runtime cloud quickstart does.
