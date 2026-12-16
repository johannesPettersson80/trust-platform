# Communication Examples

Twelve projects: eleven connect a PLC program to one protocol each, and one to two at once. Each
README sets its protocol up step by step, and the released `trust-runtime` includes every transport
they use.

| Example | Protocol | What you learn |
| --- | --- | --- |
| [Modbus/TCP](https://github.com/johannesPettersson80/trust-platform/tree/main/examples/communication/modbus_tcp) | Modbus/TCP | How `io.toml` maps the process image onto a Modbus/TCP server's registers, and what the runtime writes when it stops. |
| [MQTT](https://github.com/johannesPettersson80/trust-platform/tree/main/examples/communication/mqtt) | MQTT | How the MQTT driver's raw form carries the process image in messages, how long an input keeps a message's value, and what the runtime publishes when it stops. |
| [MQTT Traffic-Light Tag Mapping](https://github.com/johannesPettersson80/trust-platform/tree/main/examples/communication/mqtt_traffic_light) | MQTT | How `mappings` connect MQTT topics to a program's variables, which way each one goes, and when the runtime checks them. |
| [OPC UA: A PLC's Variables in an OPC UA Client](https://github.com/johannesPettersson80/trust-platform/tree/main/examples/communication/opcua) | OPC UA server | How `[runtime.opcua]` chooses what the runtime's OPC UA server publishes, where a client finds it, and why open security settings belong on a workbench only. |
| [EtherCAT](https://github.com/johannesPettersson80/trust-platform/tree/main/examples/communication/ethercat) | EtherCAT | How `io.toml` describes an EtherCAT module chain, and what changes when a real network adapter takes the mock adapter's place. |
| [EtherCAT (Field-Validated Spanish Profile)](https://github.com/johannesPettersson80/trust-platform/tree/main/examples/communication/ethercat_field_validated_es) | EtherCAT | How to restore an EK1100 and EL2008 profile that was tested on real hardware, and what to adapt on another bench: the adapter name, the module order and the output mapping. |
| [GPIO (Edge I/O Mapping)](https://github.com/johannesPettersson80/trust-platform/tree/main/examples/communication/gpio) | GPIO | How `%IX` and `%QX` bits map to GPIO lines, why debounce and the initial output state are commissioning decisions, and how to validate the configuration before touching hardware permissions. |
| [Beckhoff ADS Symbol Import](https://github.com/johannesPettersson80/trust-platform/tree/main/examples/communication/ads_line1) | ADS client | How TwinCAT symbols become generated ST globals from a cached snapshot that builds without a PLC, and how `[runtime.ads]` turns the reviewed bindings into live updates. |
| [ADS Server](https://github.com/johannesPettersson80/trust-platform/tree/main/examples/communication/ads_server_basic) | ADS server | How `[runtime.ads_server]` serves declared globals as ADS symbols to clients pinned by their source address, with writes off unless a symbol is made writable. |
| [TCP Client: A Weighing Station Asks Its Scale](https://github.com/johannesPettersson80/trust-platform/tree/main/examples/communication/tcp_client) | TCP, from Structured Text | How a program reaches a device of its own protocol with `Comm.TcpClient`, finds where each reply ends in a stream of bytes, and learns from the runtime why the device went away and when it came back. |
| [Siemens S7: A Press Cell Reads and Writes Its CPU](https://github.com/johannesPettersson80/trust-platform/tree/main/examples/communication/s7_press) | Siemens S7 communication (PUT/GET) | How `s7.toml` binds a CPU's data block to a program's globals, what the quality of a point tells, and how the runtime names why a CPU or a point failed. |
| [Two I/O Drivers: Modbus/TCP and MQTT](https://github.com/johannesPettersson80/trust-platform/tree/main/examples/communication/multi_driver) | Modbus/TCP and MQTT | How `io.drivers` puts two I/O drivers in one runtime, why each must fill only its own inputs, and what both get when the runtime stops. |
