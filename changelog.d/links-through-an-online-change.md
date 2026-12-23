### Fixed

- An online change whose program no longer has a variable that a link of the runtime uses, or gives it a
  type that the link does not take, is refused with the reason, and the running program goes on. This
  holds for MQTT mappings and for the points of `s7.toml`, `enip.toml`, `ads.toml` and
  `opcua_client.toml`. The change was accepted before: with MQTT and with written EtherNet/IP points the
  PLC stopped at the next scan, and with every link the runtime did not start again with the changed
  program after a restart or a power cut (specification 11 §6.7.1).
- An online change may give the process image another size beside MQTT mappings, and a mapping goes on
  with its variable's new type, both without a restart (specification 32 §5).
- A constant that an MQTT mapping or a point of `s7.toml`, `enip.toml`, `ads.toml` or
  `opcua_client.toml` would fill is refused at the start and at an online change, with its name. The
  first value stopped the PLC or was lost without a word.
- The quality of an EtherNet/IP point is right again after a cold restart; it stayed `Stale` until the
  quality changed (specification 50 §5 item 4).
