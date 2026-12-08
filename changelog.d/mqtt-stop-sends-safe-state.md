### Fixed

- A runtime that ends its process after a stop, such as `ctl shutdown --exit` or a termination signal, sends
  its MQTT safe state first: it waits up to 200 ms for the publish and the DISCONNECT. The process could end
  before the broker got the safe state.
