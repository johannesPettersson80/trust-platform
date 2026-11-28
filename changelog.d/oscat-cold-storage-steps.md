### Changed

- The OSCAT example `cold_storage_alarm`, the worked example of the OSCAT and OSCAT OOP manuals, walks through both
  of its projects step by step, with the output of real test runs, and explains how to choose a hysteresis band's
  limits: its alarm clears below -30 °C, which suits a chamber that runs colder than that, and a freezer held at
  -22 °C needs a narrower band. Its alarm is now named `WarmAlarm`, as it watches the chamber's temperature (it
  was `DoorAlarm`). The two short READMEs of its projects are gone.
