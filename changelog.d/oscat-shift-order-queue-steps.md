### Fixed

- OSCAT example `shift_order_queue` runs a queue from which the line pulls its next order itself, with a
  backlog flag at 8 and the carry-over at the shift's end; it took the same orders in every scan and
  duplicated `production_queue`.
