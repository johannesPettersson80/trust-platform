### Fixed

- Devices & Connections' **Add channels** writes the chosen EtherCAT channels on the bus whose
  **Browse channels** pane they were chosen in. With two EtherCAT buses, channels chosen on the
  second bus used to overwrite the first bus with the second bus's settings and channels. The bus's
  other settings, and whether it is enabled, stay as they were. A bus that another editor changed
  after the canvas showed it is refused with nothing written, as the inspector's form refuses it.
- The channels of an EtherCAT SubDevice that a search found go to the project's bus on that
  SubDevice's adapter. They used to overwrite the first bus with the SubDevice's model, slot and
  vendor. Where the project configures no bus on that adapter, or several, nothing is written and
  the pane says why.
- On the canvas, **Add channels** and **Expose selected** start from the settings that the project's
  files hold, as the inspector's form does. They used to start from the running runtime's settings,
  so that, while a runtime deployed from another folder ran, choosing globals wrote, for example,
  its OPC UA port over the project's. A connection of another runtime than the open project's is
  refused with the reason, and while the project's files cannot be read, Expose writes nothing and
  says why.
