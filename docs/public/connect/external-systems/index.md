# External Systems

## Quick Guide

| Protocol | Best for | Go to |
| --- | --- | --- |
| Modbus TCP | register-oriented PLC/device integration | [Modbus TCP](modbus-tcp.md) |
| MQTT | brokered event and message exchange | [MQTT](mqtt.md) |
| OPC UA | exposing runtime variables to OPC UA clients | [OPC UA](opc-ua.md) |
| Beckhoff ADS | importing TwinCAT symbols into truST globals, or exposing truST globals to ADS clients | [Beckhoff ADS](ads.md) |
| EtherNet/IP | reading and writing the tags of Allen-Bradley Logix controllers | [EtherNet/IP](ethernet-ip.md) |
| Siemens S7 | reading and writing the data blocks, flags, inputs and outputs of S7-300, S7-400, S7-1200 and S7-1500 CPUs | [Siemens S7](s7.md) |

## Picking The Right Protocol

- Choose Modbus TCP when the other side expects coils/registers and you want a classic industrial register model.
- Choose MQTT when you need pub/sub messaging through a broker.
- Choose OPC UA when the other side is an OPC UA client and needs a richer address-space view of runtime data.
- Choose Beckhoff ADS when TwinCAT or ADS-native tooling is involved. In client
  mode, truST imports named TwinCAT symbols. In server mode, truST exposes
  selected runtime globals as ADS symbols. ADS setup runs from the selected
  runtime host; truST mDNS runtime discovery is not the same thing as ADS target
  discovery or ADS server routing.
- Choose EtherNet/IP when the other side is a ControlLogix or CompactLogix controller whose tags the
  program reads or writes, cyclically from `enip.toml` or one at a time with `Comm.EnipMessage`.
- Choose Siemens S7 when the other side is a Siemens CPU. truST is the client: it reads and writes
  the CPU's data blocks, flags, inputs and outputs over S7 communication (PUT/GET), with no add-on
  product, and shows each CPU as a link with its state and its latest error.

## Related

- [Protocol Matrix](../protocol-matrix.md)
- [Networking And Remote Access](../networking-and-remote-access.md)
