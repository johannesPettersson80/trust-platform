### Fixed

- In a workspace with several folders, Connect started its debug session in the first folder, whatever runtime it
  connected to, so the session named another project than the runtime's and inline values stayed empty. The session now
  starts in the folder of the runtime's project: the folder whose settings named it, a managed runtime's project, or
  the folder Devices & Connections reads.
