### Fixed

- Devices & Connections canvas: a link's arrow follows the link's direction, as the panel draws it: at the counterpart
  for outbound traffic, at the runtime for inbound traffic, and none for publish/subscribe, observed and policy links.
  The canvas guessed it from the runtime's role, so an MQTT client's publish/subscribe link pointed outward.
