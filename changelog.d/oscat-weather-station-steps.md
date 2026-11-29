### Fixed

- The OSCAT example `weather_station_conversion`: its classic test compared each conversion with itself, which
  passes whatever the function gives; it now checks values worked out from the Beaufort formula and the compass
  (10 m/s is force 5, 225 degrees is SW). The classic program asked `DEG_TO_DIR` for `N := 4` digits, which upstream
  OSCAT does not define; it now asks for three, sixteen points. The OOP program sets its components up once, and a new
  test checks the components against worked values.

### Changed

- The OSCAT example `weather_station_conversion` walks through both of its projects step by step, with the output of
  real test runs. The two short READMEs of its projects are gone.
