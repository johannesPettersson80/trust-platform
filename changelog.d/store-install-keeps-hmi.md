### Fixed

- A program installed into a program store with `ctl install` or `POST /api/deploy` keeps the HMI that the
  runtime serves; the new bundle had no `hmi/` folder, so the HMI disappeared.
