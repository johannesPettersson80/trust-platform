### Fixed

- OSCAT example `pharma_filling_builder_state` fills each new vial once, weighs it 300 ms after the fill, and
  stops the pump in a fault after a 5 s fill until a reset (`%IX0.3`, `FaultOut` on `%QX0.2`). It filled a
  vial again while the start was held, and its OOP program never filled.
