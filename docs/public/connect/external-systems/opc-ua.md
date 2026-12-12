# OPC UA

## First things to decide

- which symbols should be exposed?
- what endpoint and namespace URI should clients see?
- what security policy and mode are acceptable for the network?
- is anonymous access ever acceptable for this deployment?

Success means you can decide whether OPC UA belongs in this deployment, which
symbols are exposed, and how clients connect and authenticate.

Use MQTT or Modbus instead when the integration is clearly pub/sub telemetry or
register-oriented device exchange.

## Which variables are published

The server publishes the configuration's globals by their declared names and
each program instance's own variables as `Instance.Variable`, such as `App.Speed`
for the variable `Speed` of the program instance `App`. `[runtime.opcua] expose`
narrows them with glob patterns, `expose = ["App.*", "TankLevel"]`; without
patterns every variable is published, at most `max_nodes` of them, the globals
first. Instances of function blocks and classes, the members of instances and
structures, and variables marked `{attribute 'hide'}` are not published. A
pattern that matches no variable the server can publish, such as a misspelt name,
is warned about once the server runs and by `trust-runtime validate`, and VS
Code underlines it as you type; hovering a pattern there lists the variables
that it matches. See [runtime.toml -> runtime.opcua](../../reference/config/runtime-toml.md).

## Example and commissioning guide

--8<-- "examples/communication/opcua/README.md:3"

## Related

- [runtime.toml -> runtime.opcua](../../reference/config/runtime-toml.md)
- [Protocol Matrix](../protocol-matrix.md)
