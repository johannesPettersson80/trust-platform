### Fixed

- The single-axis motion blocks keep each command on the axis of its `Execute` and refuse a new `Execute` on
  another axis with `mcERR_AxisChanged` while it runs; a changed `Axis` input could end the command as aborted
  or take another block's command. `MC_Stop` releases the axis that it holds.
