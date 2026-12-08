### Added

- The Plant library's control valve, variable-speed motors and heater implement `IControlledDevice`:
  `FollowsAuto()` and `GetActualValue()` let a controller track a device that an interlock, Manual, a stop or
  a missing permissive holds, without windup or bump.
