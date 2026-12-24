# EtherCAT

EtherCAT proof is incomplete until the real host, bus, and devices are
validated. Keep the safe-state condition explicit before energizing outputs.

Use [I/O Binding](io-binding.md) first if you are still mapping variables to
addresses rather than choosing a fieldbus backend.

## In VS Code

1. Open [Devices & Connections](../communication-panel.md) and choose **Add device** on the
   runtime that is wired to the bus, then **EtherCAT**.
2. Choose the network port that the cable is plugged into. The form offers the ports of the
   computer that the program runs on, and **Without hardware** to try the program first.
3. Add the terminals in their order on the cable, the coupler first. truST knows the coupler
   EK1100 and the digital terminals EL1… and EL2….
4. Choose **Add**. truST declares a variable for each channel, such as `EL1008_1_Channel_3` for
   the third channel of the terminal at place 1. **Choose channels** in the panel of the bus says
   which of them your program gets.

## Backend Guide

--8<-- "docs/guides/ETHERCAT_BACKEND_V1.md:3"

## Related

- [Protocol Matrix](../protocol-matrix.md)
- [Driver Matrix](driver-matrix.md)
- [Connectivity examples](../../examples/connectivity.md)
