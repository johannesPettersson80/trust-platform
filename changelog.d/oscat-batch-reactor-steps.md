### Fixed

- OSCAT example `multi_product_batch_reactor` now works its reactor, which it never did: every recipe runs
  charge, heat, hold, sample and cool, with a PI controller, a timed hold, the laboratory's release (`%IX0.6`)
  and an alarm reset (`%IX0.7`).
