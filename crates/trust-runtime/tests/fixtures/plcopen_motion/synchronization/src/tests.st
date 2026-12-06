TEST_PROGRAM plcopen_motion_synchronization_gearin_follows_a_master_moved_by_single_axis_moves
(* PLCopen Part 1 v2.0 §2.1: a coupling puts the slave in SynchronizedMotion, and 'Connecting a slave
   axis to a master axis has no influence on the master axis'; §4.5 MC_GearIn: the slave follows the
   master at RatioNumerator / RatioDenominator. The master moves with MC_MoveAbsolute, whose virtual
   axis is at its set position from the move's start; the slave is read with MC_ReadActualPosition.
   Ratio 2/1 from master 0 and slave 0: master 10 -> slave 0 + (10 - 0) * 2 = 20, master 15 ->
   slave 30. InGear from the first call, while the master stands (§2.4.1: 'Inxxx' is set when the
   set value equals the commanded value, which the virtual slave reaches at once). Catches a
   coupling that never moves the slave in a user's program (it moved only under a test helper), a
   slave written to a copy of its own, a coupling that changes the master's state, and InGear
   withheld until the master moves. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    MoveMaster : MC_MoveAbsolute;
    GearIn : MC_GearIn;
    ReadSlave : MC_ReadActualPosition;
    MasterStatus : MC_ReadStatus;
    SlaveStatus : MC_ReadStatus;
END_VAR

Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.Busy);
ASSERT_TRUE(GearIn.Active);
ASSERT_TRUE(GearIn.InGear);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.SynchronizedMotion);
ASSERT_FALSE(SlaveStatus.Standstill);
MasterStatus(Axis := Master, Enable := TRUE);
ASSERT_TRUE(MasterStatus.Standstill);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.InGear);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#20.0);
MasterStatus(Axis := Master, Enable := TRUE);
ASSERT_TRUE(MasterStatus.DiscreteMotion);
ASSERT_FALSE(MasterStatus.SynchronizedMotion);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveMaster.Done);
MasterStatus(Axis := Master, Enable := TRUE);
ASSERT_TRUE(MasterStatus.Standstill);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#15.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#30.0);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.SynchronizedMotion);
ASSERT_TRUE(GearIn.Busy);
ASSERT_FALSE(GearIn.CommandAborted);
ASSERT_FALSE(GearIn.Error);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_master_value_source_selects_the_set_or_the_actual_position
(* PLCopen Part 1 v2.0 MC_SOURCE: mcSetValue couples to the master's set position, mcActualValue to
   its actual position. The virtual master's MC_MoveAbsolute sets its set position at the move's
   start and its actual position at Done. Ratio 1/1 from 0: master set 10 and actual 0 -> the
   set-coupled slave 10, the actual-coupled slave 0; after Done both 10. Catches a source ignored,
   or read from the wrong position. *)
VAR
    Master : AXIS_REF;
    SlaveSet : AXIS_REF;
    SlaveActual : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSet : MC_Power;
    PowerActual : MC_Power;
    MoveMaster : MC_MoveAbsolute;
    GearSet : MC_GearIn;
    GearActual : MC_GearIn;
    ReadSet : MC_ReadActualPosition;
    ReadActual : MC_ReadActualPosition;
END_VAR

Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
SlaveSet.AxisId := UDINT#2;
SlaveSet.InternalIndex := UINT#2;
SlaveActual.AxisId := UDINT#3;
SlaveActual.InternalIndex := UINT#3;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSet(Axis := SlaveSet, Enable := TRUE);
PowerActual(Axis := SlaveActual, Enable := TRUE);
GearSet(Master := Master, Slave := SlaveSet, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearActual(Master := Master, Slave := SlaveActual, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcActualValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearSet(Master := Master, Slave := SlaveSet, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearActual(Master := Master, Slave := SlaveActual, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcActualValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadSet(Axis := SlaveSet, Enable := TRUE);
ASSERT_TRUE(ReadSet.Position = REAL#10.0);
ReadActual(Axis := SlaveActual, Enable := TRUE);
ASSERT_TRUE(ReadActual.Position = REAL#0.0);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveMaster.Done);
GearSet(Master := Master, Slave := SlaveSet, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearActual(Master := Master, Slave := SlaveActual, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcActualValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadSet(Axis := SlaveSet, Enable := TRUE);
ASSERT_TRUE(ReadSet.Position = REAL#10.0);
ReadActual(Axis := SlaveActual, Enable := TRUE);
ASSERT_TRUE(ReadActual.Position = REAL#10.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_gearinpos_startsync_then_insync
(* PLCopen Part 1 v2.0 §4.7 MC_GearInPos: StartSync when the master reaches MasterSyncPosition -
   MasterStartDistance, InSync at MasterSyncPosition with the slave at SlaveSyncPosition, which then
   follows at the ratio; §2.1: the slave is in SynchronizedMotion from the command's start. Sync at
   master 20 and slave 100, start distance 5, ratio 1/1: master 14 -> nothing, 15 -> StartSync for
   one call, 20 -> InSync with the slave at 100, 26 -> slave 100 + (26 - 20) = 106. Catches a slave
   in another state before it is in sync, a StartSync that stays TRUE, a slave moved before it is in
   sync and one that does not follow. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    MoveMaster : MC_MoveAbsolute;
    GearInPos : MC_GearInPos;
    ReadSlave : MC_ReadActualPosition;
    SlaveStatus : MC_ReadStatus;
END_VAR

Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
GearInPos(Master := Master, Slave := Slave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearInPos.Busy);
ASSERT_TRUE(GearInPos.Active);
ASSERT_FALSE(GearInPos.StartSync);
ASSERT_FALSE(GearInPos.InSync);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.SynchronizedMotion);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#14.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearInPos(Master := Master, Slave := Slave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(GearInPos.StartSync);
ASSERT_FALSE(GearInPos.InSync);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#0.0);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#14.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#15.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearInPos(Master := Master, Slave := Slave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearInPos.StartSync);
ASSERT_FALSE(GearInPos.InSync);
GearInPos(Master := Master, Slave := Slave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(GearInPos.StartSync);
ASSERT_FALSE(GearInPos.InSync);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#0.0);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#15.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearInPos(Master := Master, Slave := Slave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearInPos.InSync);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#100.0);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#26.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearInPos(Master := Master, Slave := Slave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearInPos.InSync);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#106.0);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.SynchronizedMotion);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_camin_absolute_and_relative_master_positions_are_distinct
(* PLCopen Part 1 v2.0 §4.3 MC_CamIn: with StartMode mcAbsolute the cam reads the master's position
   itself, with mcRelative the master's distance from where the cam started. The cam maps master 0,
   10, 20, 30 to slave 0, 5, 15, 30 and syncs at MasterSyncPosition; the master stops at the cam's
   points. Absolute, sync at 10: master 0 -> not in sync, the slave stays at 0; master 10 -> slave
   5; master 20 -> 15. Relative, started at master 10 and sync at 20: master 20 -> cam position
   20 - 10 = 10 -> slave 5 (absolute gives 15). Catches the start mode ignored and a cam that moves
   the slave before it is in sync. *)
VAR
    MasterAbs : AXIS_REF;
    SlaveAbs : AXIS_REF;
    MasterRel : AXIS_REF;
    SlaveRel : AXIS_REF;
    PowerMasterAbs : MC_Power;
    PowerSlaveAbs : MC_Power;
    PowerMasterRel : MC_Power;
    PowerSlaveRel : MC_Power;
    MoveMasterAbs : MC_MoveAbsolute;
    MoveMasterRel : MC_MoveAbsolute;
    CamTable : MC_CAM_REF;
    SelectAbs : MC_CamTableSelect;
    SelectRel : MC_CamTableSelect;
    CamInAbs : MC_CamIn;
    CamInRel : MC_CamIn;
    ReadAbs : MC_ReadActualPosition;
    ReadRel : MC_ReadActualPosition;
    StatusAbs : MC_ReadStatus;
END_VAR

CamTable.CamId := UINT#21;
CamTable.NumberOfPairs := UINT#4;
CamTable.IsAbsolute := TRUE;
CamTable.MasterPosition0 := REAL#0.0;
CamTable.MasterPosition1 := REAL#10.0;
CamTable.MasterPosition2 := REAL#20.0;
CamTable.MasterPosition3 := REAL#30.0;
CamTable.SlavePosition0 := REAL#0.0;
CamTable.SlavePosition1 := REAL#5.0;
CamTable.SlavePosition2 := REAL#15.0;
CamTable.SlavePosition3 := REAL#30.0;
MasterAbs.AxisId := UDINT#1;
MasterAbs.InternalIndex := UINT#1;
SlaveAbs.AxisId := UDINT#2;
SlaveAbs.InternalIndex := UINT#2;
MasterRel.AxisId := UDINT#3;
MasterRel.InternalIndex := UINT#3;
SlaveRel.AxisId := UDINT#4;
SlaveRel.InternalIndex := UINT#4;
PowerMasterAbs(Axis := MasterAbs, Enable := TRUE);
PowerSlaveAbs(Axis := SlaveAbs, Enable := TRUE);
PowerMasterRel(Axis := MasterRel, Enable := TRUE);
PowerSlaveRel(Axis := SlaveRel, Enable := TRUE);
SelectAbs(Master := MasterAbs, Slave := SlaveAbs, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
SelectAbs(Master := MasterAbs, Slave := SlaveAbs, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(SelectAbs.Done);
CamInAbs(Master := MasterAbs, Slave := SlaveAbs, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#21, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(CamInAbs.Active);
ASSERT_FALSE(CamInAbs.InSync);
StatusAbs(Axis := SlaveAbs, Enable := TRUE);
ASSERT_TRUE(StatusAbs.SynchronizedMotion);
ReadAbs(Axis := SlaveAbs, Enable := TRUE);
ASSERT_TRUE(ReadAbs.Position = REAL#0.0);
MoveMasterAbs(Axis := MasterAbs, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
CamInAbs(Master := MasterAbs, Slave := SlaveAbs, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#21, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(CamInAbs.InSync);
ReadAbs(Axis := SlaveAbs, Enable := TRUE);
ASSERT_TRUE(ReadAbs.Position = REAL#5.0);
MoveMasterAbs(Axis := MasterAbs, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMasterAbs(Axis := MasterAbs, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
CamInAbs(Master := MasterAbs, Slave := SlaveAbs, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#21, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadAbs(Axis := SlaveAbs, Enable := TRUE);
ASSERT_TRUE(ReadAbs.Position = REAL#15.0);

SelectRel(Master := MasterRel, Slave := SlaveRel, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
SelectRel(Master := MasterRel, Slave := SlaveRel, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
MoveMasterRel(Axis := MasterRel, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMasterRel(Axis := MasterRel, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
CamInRel(Master := MasterRel, Slave := SlaveRel, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#20.0, StartMode := MC_START_MODE#mcRelative, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#21, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(CamInRel.Active);
ASSERT_FALSE(CamInRel.InSync);
MoveMasterRel(Axis := MasterRel, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
CamInRel(Master := MasterRel, Slave := SlaveRel, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#20.0, StartMode := MC_START_MODE#mcRelative, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#21, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(CamInRel.InSync);
ReadRel(Axis := SlaveRel, Enable := TRUE);
ASSERT_TRUE(ReadRel.Position = REAL#5.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_cam_table_select_prepares_camtableid_and_rejects_delayed
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    Probe : TRUST_SYNC_TestProbe;
    CamTable : MC_CAM_REF;
    SelectCam : MC_CamTableSelect;
    DelayedSelect : MC_CamTableSelect;
END_VAR

Master.AxisId := UDINT#7;
Master.InternalIndex := UINT#7;
Slave.AxisId := UDINT#8;
Slave.InternalIndex := UINT#8;
CamTable.CamId := UINT#11;
CamTable.NumberOfPairs := UINT#4;
CamTable.IsAbsolute := TRUE;
CamTable.MasterPosition0 := REAL#0.0;
CamTable.MasterPosition1 := REAL#10.0;
CamTable.MasterPosition2 := REAL#20.0;
CamTable.MasterPosition3 := REAL#30.0;
CamTable.SlavePosition0 := REAL#0.0;
CamTable.SlavePosition1 := REAL#5.0;
CamTable.SlavePosition2 := REAL#15.0;
CamTable.SlavePosition3 := REAL#30.0;

SelectCam(Master := Master, Slave := Slave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(SelectCam.Busy);
ASSERT_FALSE(SelectCam.Done);
SelectCam(Master := Master, Slave := Slave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_FALSE(SelectCam.Busy);
ASSERT_TRUE(SelectCam.Done);
ASSERT_TRUE(SelectCam.CamTableID = UINT#11);
Probe(Axis := Slave);
ASSERT_TRUE(Probe.SelectedCamReady);
ASSERT_TRUE(Probe.SelectedCamID = UINT#11);

DelayedSelect(Master := Master, Slave := Slave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcDelayed);
ASSERT_TRUE(DelayedSelect.Error);
ASSERT_TRUE(DelayedSelect.ErrorID = WORD#16#0500);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_camout_leaves_synchronized_motion_without_standstill
(* PLCopen Part 1 v2.0 §2.1: MC_CamOut takes the slave from SynchronizedMotion to ContinuousMotion
   and errors in any other state; §4.4: it disengages the slave at once. The cam (master 0, 10, 20, 30
   -> slave 0, 5, 15, 30) put the slave at 5 at master 10; after MC_CamOut a master at 25 (15 on the
   cam) leaves it at 5. Catches a slave left in SynchronizedMotion or brought to Standstill, a slave
   that still follows the master, and a second MC_CamOut that is not refused. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    MoveMaster : MC_MoveAbsolute;
    CamTable : MC_CAM_REF;
    SelectCam : MC_CamTableSelect;
    CamIn : MC_CamIn;
    CamOut : MC_CamOut;
    ReadSlave : MC_ReadActualPosition;
    SlaveStatus : MC_ReadStatus;
END_VAR

CamTable.CamId := UINT#31;
CamTable.NumberOfPairs := UINT#4;
CamTable.IsAbsolute := TRUE;
CamTable.MasterPosition0 := REAL#0.0;
CamTable.MasterPosition1 := REAL#10.0;
CamTable.MasterPosition2 := REAL#20.0;
CamTable.MasterPosition3 := REAL#30.0;
CamTable.SlavePosition0 := REAL#0.0;
CamTable.SlavePosition1 := REAL#5.0;
CamTable.SlavePosition2 := REAL#15.0;
CamTable.SlavePosition3 := REAL#30.0;
Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
SelectCam(Master := Master, Slave := Slave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
SelectCam(Master := Master, Slave := Slave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#31, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#31, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(CamIn.InSync);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#5.0);
CamOut(Slave := Slave, Execute := TRUE);
ASSERT_TRUE(CamOut.Done);
ASSERT_FALSE(CamOut.Error);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#31, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(CamIn.CommandAborted);
ASSERT_FALSE(CamIn.Busy);
ASSERT_FALSE(CamIn.Active);
ASSERT_FALSE(CamIn.InSync);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.ContinuousMotion);
ASSERT_FALSE(SlaveStatus.Standstill);
ASSERT_FALSE(SlaveStatus.SynchronizedMotion);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#25.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#31, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#5.0);
CamOut(Slave := Slave, Execute := FALSE);
CamOut(Slave := Slave, Execute := TRUE);
ASSERT_TRUE(CamOut.Error);
ASSERT_TRUE(CamOut.ErrorID = WORD#16#0200);
ASSERT_FALSE(CamOut.Done);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_camin_missing_selected_cam_errors
(* The cam is chosen with MC_CamTableSelect, whose CamTableID MC_CamIn names (PLCopen Part 1 v2.0
   §4.2, §4.3). A powered slave with no cam selected refuses MC_CamIn. Catches a cam started
   without a table. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    CamIn : MC_CamIn;
    SlaveStatus : MC_ReadStatus;
END_VAR

Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#1, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(CamIn.Error);
ASSERT_TRUE(CamIn.ErrorID = WORD#16#0102);
ASSERT_FALSE(CamIn.Busy);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_couplings_are_refused_on_a_disabled_or_faulted_slave
(* PLCopen Part 1 v2.0 §2.1: in Disabled 'the movement of the axis is not influenced by the FBs'
   (mcERR_NotPowered, 16#0105) and in ErrorStop 'There is no further motion command accepted until a
   reset has been done' (mcERR_InvalidState, 16#0100), as the single-axis blocks refuse; §2.4.1:
   Error and ErrorID reset with the falling edge of Execute. After MC_Reset the slave couples.
   Catches a coupling that takes an unpowered or faulted slave to SynchronizedMotion, and an error
   that outlives Execute. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    Faulted : AXIS_REF;
    PowerMaster : MC_Power;
    PowerFaulted : MC_Power;
    Seed : TRUST_MOTION_TestAxisSeed;
    ResetFaulted : MC_Reset;
    CamTable : MC_CAM_REF;
    SelectCam : MC_CamTableSelect;
    GearIn : MC_GearIn;
    GearInPos : MC_GearInPos;
    CamIn : MC_CamIn;
    GearFaulted : MC_GearIn;
    SlaveStatus : MC_ReadStatus;
    FaultedStatus : MC_ReadStatus;
END_VAR

CamTable.CamId := UINT#41;
CamTable.NumberOfPairs := UINT#4;
CamTable.IsAbsolute := TRUE;
CamTable.MasterPosition0 := REAL#0.0;
CamTable.MasterPosition1 := REAL#10.0;
CamTable.MasterPosition2 := REAL#20.0;
CamTable.MasterPosition3 := REAL#30.0;
CamTable.SlavePosition0 := REAL#0.0;
CamTable.SlavePosition1 := REAL#5.0;
CamTable.SlavePosition2 := REAL#15.0;
CamTable.SlavePosition3 := REAL#30.0;
Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
Faulted.AxisId := UDINT#3;
Faulted.InternalIndex := UINT#3;
PowerMaster(Axis := Master, Enable := TRUE);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.Error);
ASSERT_TRUE(GearIn.ErrorID = WORD#16#0105);
ASSERT_FALSE(GearIn.Busy);
ASSERT_FALSE(GearIn.Active);
GearInPos(Master := Master, Slave := Slave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearInPos.Error);
ASSERT_TRUE(GearInPos.ErrorID = WORD#16#0105);
SelectCam(Master := Master, Slave := Slave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
SelectCam(Master := Master, Slave := Slave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(SelectCam.Done);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#41, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(CamIn.Error);
ASSERT_TRUE(CamIn.ErrorID = WORD#16#0105);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.Disabled);
ASSERT_FALSE(SlaveStatus.SynchronizedMotion);
GearIn(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(GearIn.Error);
ASSERT_TRUE(GearIn.ErrorID = WORD#16#0000);

PowerFaulted(Axis := Faulted, Enable := TRUE);
Seed(Axis := Faulted, ResetDefaults := FALSE, ApplyState := TRUE, State := MC_AXIS_STATUS#mcErrorStop, ApplyAxisError := TRUE, AxisErrorID := WORD#16#7001);
GearFaulted(Master := Master, Slave := Faulted, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearFaulted.Error);
ASSERT_TRUE(GearFaulted.ErrorID = WORD#16#0100);
ASSERT_FALSE(GearFaulted.Busy);
FaultedStatus(Axis := Faulted, Enable := TRUE);
ASSERT_TRUE(FaultedStatus.ErrorStop);
ASSERT_FALSE(FaultedStatus.SynchronizedMotion);
ResetFaulted(Axis := Faulted, Execute := TRUE);
ASSERT_TRUE(ResetFaulted.Done);
GearFaulted(Master := Master, Slave := Faulted, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearFaulted(Master := Master, Slave := Faulted, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(GearFaulted.Error);
ASSERT_TRUE(GearFaulted.Busy);
ASSERT_TRUE(GearFaulted.Active);
FaultedStatus(Axis := Faulted, Enable := TRUE);
ASSERT_TRUE(FaultedStatus.SynchronizedMotion);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_a_stopping_slave_refuses_an_aborting_coupling_and_holds_a_buffered_one
(* PLCopen Part 1 v2.0 §3.3 MC_Stop: while the axis is Stopping no other FB can move it, so an
   aborting coupling is refused (mcERR_InvalidState, 16#0100); Table 4: MC_Stop can be followed by a
   buffered command, which starts at 'Done AND NOT Execute'. The buffered MC_GearIn (ratio 1/1)
   starts at the stop's release from master 0 and slave 0, so master 10 -> slave 10. Catches a
   coupling that overrides a held stop, a buffered one refused, and a buffered one that starts
   before the release. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    StopSlave : MC_Stop;
    MoveMaster : MC_MoveAbsolute;
    GearAborting : MC_GearIn;
    GearBuffered : MC_GearIn;
    ReadSlave : MC_ReadActualPosition;
    SlaveStatus : MC_ReadStatus;
END_VAR

Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
StopSlave(Axis := Slave, Execute := TRUE, Deceleration := REAL#10.0, Jerk := REAL#0.0);
ASSERT_TRUE(StopSlave.Done);
GearAborting(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearAborting.Error);
ASSERT_TRUE(GearAborting.ErrorID = WORD#16#0100);
GearBuffered(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(GearBuffered.Error);
ASSERT_TRUE(GearBuffered.Busy);
ASSERT_FALSE(GearBuffered.Active);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.Stopping);
GearBuffered(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(GearBuffered.Active);
StopSlave(Axis := Slave, Execute := FALSE, Deceleration := REAL#10.0, Jerk := REAL#0.0);
GearBuffered(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearBuffered.Busy);
ASSERT_TRUE(GearBuffered.Active);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.SynchronizedMotion);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearBuffered(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#10.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_power_off_or_stop_ends_a_coupling
(* PLCopen Part 1 v2.0 §2.1: MC_Power with Enable FALSE takes the axis to Disabled, and 'Any on-going
   motion commands on the axis are aborted (CommandAborted)'; §3.3: MC_Stop 'aborts any ongoing
   Function Block execution'; §2.4.1: CommandAborted resets with the falling edge of Execute. Ratio
   1/1: the slave is at 10 with the master at 10, and stays at 10 when the master then moves to 20.
   Catches a coupling that survives a power off or a stop and keeps moving the slave. *)
VAR
    MasterA : AXIS_REF;
    SlaveA : AXIS_REF;
    MasterB : AXIS_REF;
    SlaveB : AXIS_REF;
    PowerMasterA : MC_Power;
    PowerSlaveA : MC_Power;
    PowerMasterB : MC_Power;
    PowerSlaveB : MC_Power;
    MoveMasterA : MC_MoveAbsolute;
    MoveMasterB : MC_MoveAbsolute;
    StopSlaveB : MC_Stop;
    GearA : MC_GearIn;
    GearB : MC_GearIn;
    ReadA : MC_ReadActualPosition;
    ReadB : MC_ReadActualPosition;
    StatusA : MC_ReadStatus;
    StatusB : MC_ReadStatus;
END_VAR

MasterA.AxisId := UDINT#1;
MasterA.InternalIndex := UINT#1;
SlaveA.AxisId := UDINT#2;
SlaveA.InternalIndex := UINT#2;
MasterB.AxisId := UDINT#3;
MasterB.InternalIndex := UINT#3;
SlaveB.AxisId := UDINT#4;
SlaveB.InternalIndex := UINT#4;
PowerMasterA(Axis := MasterA, Enable := TRUE);
PowerSlaveA(Axis := SlaveA, Enable := TRUE);
PowerMasterB(Axis := MasterB, Enable := TRUE);
PowerSlaveB(Axis := SlaveB, Enable := TRUE);
GearA(Master := MasterA, Slave := SlaveA, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMasterA(Axis := MasterA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearA(Master := MasterA, Slave := SlaveA, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadA(Axis := SlaveA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#10.0);
PowerSlaveA(Axis := SlaveA, Enable := FALSE);
GearA(Master := MasterA, Slave := SlaveA, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearA.CommandAborted);
ASSERT_FALSE(GearA.Busy);
ASSERT_FALSE(GearA.Active);
ASSERT_FALSE(GearA.Error);
MoveMasterA(Axis := MasterA, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMasterA(Axis := MasterA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearA(Master := MasterA, Slave := SlaveA, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadA(Axis := SlaveA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#10.0);
StatusA(Axis := SlaveA, Enable := TRUE);
ASSERT_TRUE(StatusA.Disabled);
GearA(Master := MasterA, Slave := SlaveA, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(GearA.CommandAborted);

GearB(Master := MasterB, Slave := SlaveB, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMasterB(Axis := MasterB, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearB(Master := MasterB, Slave := SlaveB, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadB(Axis := SlaveB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#10.0);
StopSlaveB(Axis := SlaveB, Execute := TRUE, Deceleration := REAL#10.0, Jerk := REAL#0.0);
GearB(Master := MasterB, Slave := SlaveB, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearB.CommandAborted);
ASSERT_FALSE(GearB.Busy);
ASSERT_FALSE(GearB.Error);
MoveMasterB(Axis := MasterB, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMasterB(Axis := MasterB, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearB(Master := MasterB, Slave := SlaveB, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadB(Axis := SlaveB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#10.0);
StatusB(Axis := SlaveB, Enable := TRUE);
ASSERT_TRUE(StatusB.Stopping);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_an_axis_error_ends_a_coupling_with_the_error
(* PLCopen Part 1 v2.0 §2.2.2: when the axis goes to ErrorStop, the FB that moves it sets Error, and
   every FB waiting with a buffered command sets Error too. An axis error (16#7001 here) of the
   coupled slave stops it in ErrorStop; the active and the buffered coupling end with Error and
   that error. Catches a coupling that reports CommandAborted for an error, or keeps running in
   ErrorStop. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    Seed : TRUST_MOTION_TestAxisSeed;
    GearActive : MC_GearIn;
    GearBuffered : MC_GearIn;
    SlaveStatus : MC_ReadStatus;
END_VAR

Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
GearActive(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearActive.Active);
GearBuffered(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearBuffered.Busy);
ASSERT_FALSE(GearBuffered.Active);
Seed(Axis := Slave, ResetDefaults := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#7001);
GearActive(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearActive.Error);
ASSERT_TRUE(GearActive.ErrorID = WORD#16#7001);
ASSERT_FALSE(GearActive.CommandAborted);
ASSERT_FALSE(GearActive.Busy);
ASSERT_FALSE(GearActive.Active);
GearBuffered(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearBuffered.Error);
ASSERT_TRUE(GearBuffered.ErrorID = WORD#16#7001);
ASSERT_FALSE(GearBuffered.CommandAborted);
ASSERT_FALSE(GearBuffered.Busy);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.ErrorStop);
ASSERT_FALSE(SlaveStatus.SynchronizedMotion);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_a_single_axis_move_on_the_slave_ends_its_coupling
(* PLCopen Part 1 v2.0 §4.5 MC_GearIn CommandAborted: ''Command' is aborted by another command'; an
   aborting MC_MoveAbsolute on the slave takes it to DiscreteMotion, which ends the coupling. Ratio
   1/1: slave 10 at master 10; the move takes the slave to 50, and a master at 20 leaves it there.
   Catches a coupling that keeps writing the position of a slave another block moves. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    MoveMaster : MC_MoveAbsolute;
    MoveSlave : MC_MoveAbsolute;
    GearIn : MC_GearIn;
    ReadSlave : MC_ReadActualPosition;
    SlaveStatus : MC_ReadStatus;
END_VAR

Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#10.0);
MoveSlave(Axis := Slave, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#50.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveSlave.Active);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.DiscreteMotion);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.CommandAborted);
ASSERT_FALSE(GearIn.Busy);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveSlave(Axis := Slave, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#50.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveSlave.Done);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#50.0);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.Standstill);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_an_aborting_coupling_aborts_the_slaves_motion_and_a_buffered_one_waits_for_it
(* PLCopen Part 1 v2.0 §2.4.2: a command in mcAborting 'acts immediately, even if this interrupts
   another motion', one in mcBuffered 'waits till the current FB sets its Done output'. A: the slave
   stands at 50 and moves under MC_MoveVelocity; an aborting MC_GearIn (ratio 1/1) aborts it
   (CommandAborted) and couples from there: master 10 -> slave 50 + 10 = 60. B: the slave moves to
   30 under MC_MoveAbsolute; a buffered MC_GearIn waits, while the master goes to 10, until the
   move's Done, then couples from master 10 and slave 30: master 14 -> slave 34. Catches a coupling
   that leaves the motion running, starts from another position, or does not wait. *)
VAR
    MasterA : AXIS_REF;
    SlaveA : AXIS_REF;
    MasterB : AXIS_REF;
    SlaveB : AXIS_REF;
    PowerMasterA : MC_Power;
    PowerSlaveA : MC_Power;
    PowerMasterB : MC_Power;
    PowerSlaveB : MC_Power;
    MoveMasterA : MC_MoveAbsolute;
    MoveSlaveA : MC_MoveAbsolute;
    VelocitySlaveA : MC_MoveVelocity;
    MoveMasterB : MC_MoveAbsolute;
    MoveSlaveB : MC_MoveAbsolute;
    GearA : MC_GearIn;
    GearB : MC_GearIn;
    ReadA : MC_ReadActualPosition;
    ReadB : MC_ReadActualPosition;
    StatusA : MC_ReadStatus;
    StatusB : MC_ReadStatus;
END_VAR

MasterA.AxisId := UDINT#1;
MasterA.InternalIndex := UINT#1;
SlaveA.AxisId := UDINT#2;
SlaveA.InternalIndex := UINT#2;
MasterB.AxisId := UDINT#3;
MasterB.InternalIndex := UINT#3;
SlaveB.AxisId := UDINT#4;
SlaveB.InternalIndex := UINT#4;
PowerMasterA(Axis := MasterA, Enable := TRUE);
PowerSlaveA(Axis := SlaveA, Enable := TRUE);
PowerMasterB(Axis := MasterB, Enable := TRUE);
PowerSlaveB(Axis := SlaveB, Enable := TRUE);
MoveSlaveA(Axis := SlaveA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#50.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveSlaveA(Axis := SlaveA, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#50.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveSlaveA.Done);
VelocitySlaveA(Axis := SlaveA, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(VelocitySlaveA.InVelocity);
StatusA(Axis := SlaveA, Enable := TRUE);
ASSERT_TRUE(StatusA.ContinuousMotion);
GearA(Master := MasterA, Slave := SlaveA, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearA.Active);
VelocitySlaveA(Axis := SlaveA, Execute := TRUE, ContinuousUpdate := FALSE, Velocity := REAL#5.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcPositiveDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(VelocitySlaveA.CommandAborted);
ASSERT_FALSE(VelocitySlaveA.Busy);
StatusA(Axis := SlaveA, Enable := TRUE);
ASSERT_TRUE(StatusA.SynchronizedMotion);
MoveMasterA(Axis := MasterA, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearA(Master := MasterA, Slave := SlaveA, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadA(Axis := SlaveA, Enable := TRUE);
ASSERT_TRUE(ReadA.Position = REAL#60.0);

MoveSlaveB(Axis := SlaveB, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearB(Master := MasterB, Slave := SlaveB, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearB.Busy);
ASSERT_FALSE(GearB.Active);
MoveMasterB(Axis := MasterB, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearB(Master := MasterB, Slave := SlaveB, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(GearB.Active);
StatusB(Axis := SlaveB, Enable := TRUE);
ASSERT_TRUE(StatusB.DiscreteMotion);
MoveSlaveB(Axis := SlaveB, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveSlaveB.Done);
GearB(Master := MasterB, Slave := SlaveB, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearB.Active);
StatusB(Axis := SlaveB, Enable := TRUE);
ASSERT_TRUE(StatusB.SynchronizedMotion);
ReadB(Axis := SlaveB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#30.0);
MoveMasterB(Axis := MasterB, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMasterB(Axis := MasterB, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#14.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearB(Master := MasterB, Slave := SlaveB, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ReadB(Axis := SlaveB, Enable := TRUE);
ASSERT_TRUE(ReadB.Position = REAL#34.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_gearout_and_camout_require_their_coupling
(* PLCopen Part 1 v2.0 §2.1: 'MC_GearOut, MC_CamOut: Change the state of the slave axis from
   SynchronizedMotion to ContinuousMotion. Issuing one of these FBs in any other state generates an
   error'; each ends its own kind of coupling. Catches MC_GearOut on an axis that is not coupled, and
   MC_GearOut ending a cam or MC_CamOut ending a gearing. *)
VAR
    Lone : AXIS_REF;
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    LoneGearOut : MC_GearOut;
    GearIn : MC_GearIn;
    GearOut : MC_GearOut;
    CamOut : MC_CamOut;
    SlaveStatus : MC_ReadStatus;
END_VAR

Lone.AxisId := UDINT#1;
Lone.InternalIndex := UINT#1;
Master.AxisId := UDINT#2;
Master.InternalIndex := UINT#2;
Slave.AxisId := UDINT#3;
Slave.InternalIndex := UINT#3;
LoneGearOut(Slave := Lone, Execute := TRUE);
ASSERT_TRUE(LoneGearOut.Error);
ASSERT_TRUE(LoneGearOut.ErrorID = WORD#16#0200);
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
CamOut(Slave := Slave, Execute := TRUE);
ASSERT_TRUE(CamOut.Error);
ASSERT_TRUE(CamOut.ErrorID = WORD#16#0200);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.Active);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.SynchronizedMotion);
GearOut(Slave := Slave, Execute := TRUE);
ASSERT_TRUE(GearOut.Done);
ASSERT_FALSE(GearOut.Error);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_gearout_ends_the_coupling_in_continuous_motion
(* PLCopen Part 1 v2.0 §2.1 and §4.6 MC_GearOut: the slave leaves SynchronizedMotion for
   ContinuousMotion and no longer follows the master; the coupling's block reports CommandAborted.
   Ratio 2/1: slave 20 at master 10, and still 20 when the master goes to 20. Catches a gearing that
   goes on after MC_GearOut, and a slave brought to Standstill. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    MoveMaster : MC_MoveAbsolute;
    GearIn : MC_GearIn;
    GearOut : MC_GearOut;
    ReadSlave : MC_ReadActualPosition;
    SlaveStatus : MC_ReadStatus;
END_VAR

Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#20.0);
GearOut(Slave := Slave, Execute := TRUE);
ASSERT_TRUE(GearOut.Done);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.ContinuousMotion);
ASSERT_FALSE(SlaveStatus.SynchronizedMotion);
ASSERT_FALSE(SlaveStatus.Standstill);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.CommandAborted);
ASSERT_FALSE(GearIn.Busy);
ASSERT_FALSE(GearIn.InGear);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#20.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_buffered_command_only_becomes_active_on_promotion
(* PLCopen Part 1 v2.0 §2.4.2 mcBuffered: the buffered coupling waits behind the active one. A
   buffered MC_GearIn on a slave at rest starts at once; a buffered MC_CamIn waits behind it and
   starts when MC_GearOut ends the gearing, which then reports CommandAborted, and holds the slave in
   SynchronizedMotion. Catches a buffered coupling that starts early, never starts, or leaves the
   slave in ContinuousMotion. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    MoveMaster : MC_MoveAbsolute;
    CamTable : MC_CAM_REF;
    SelectCam : MC_CamTableSelect;
    GearIn : MC_GearIn;
    CamIn : MC_CamIn;
    GearOut : MC_GearOut;
    Probe : TRUST_SYNC_TestProbe;
    ReadSlave : MC_ReadActualPosition;
    SlaveStatus : MC_ReadStatus;
END_VAR

CamTable.CamId := UINT#41;
CamTable.NumberOfPairs := UINT#4;
CamTable.IsAbsolute := TRUE;
CamTable.MasterPosition0 := REAL#0.0;
CamTable.MasterPosition1 := REAL#10.0;
CamTable.MasterPosition2 := REAL#20.0;
CamTable.MasterPosition3 := REAL#30.0;
CamTable.SlavePosition0 := REAL#0.0;
CamTable.SlavePosition1 := REAL#5.0;
CamTable.SlavePosition2 := REAL#15.0;
CamTable.SlavePosition3 := REAL#30.0;
Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
SelectCam(Master := Master, Slave := Slave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
SelectCam(Master := Master, Slave := Slave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#41, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearIn.Active);
ASSERT_TRUE(CamIn.Busy);
ASSERT_FALSE(CamIn.Active);
Probe(Axis := Slave);
ASSERT_TRUE(Probe.HasQueuedCommand);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#5.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearIn.InGear);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#5.0);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#41, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(CamIn.Active);
GearOut(Slave := Slave, Execute := TRUE);
ASSERT_TRUE(GearOut.Done);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#41, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(CamIn.Active);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearIn.CommandAborted);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.SynchronizedMotion);
Probe(Axis := Slave);
ASSERT_FALSE(Probe.HasQueuedCommand);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_aborting_command_flushes_active_and_queued_sync_commands
(* PLCopen Part 1 v2.0 §2.4.2: a command in mcAborting acts at once and 'The buffer is cleared'. An
   aborting MC_CamIn ends the active MC_GearIn and the buffered MC_GearInPos, both with
   CommandAborted. Catches an aborting coupling that leaves either one running or reported busy. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    CamTable : MC_CAM_REF;
    SelectCam : MC_CamTableSelect;
    GearIn : MC_GearIn;
    GearInPos : MC_GearInPos;
    CamIn : MC_CamIn;
END_VAR

CamTable.CamId := UINT#51;
CamTable.NumberOfPairs := UINT#4;
CamTable.IsAbsolute := TRUE;
CamTable.MasterPosition0 := REAL#0.0;
CamTable.MasterPosition1 := REAL#10.0;
CamTable.MasterPosition2 := REAL#20.0;
CamTable.MasterPosition3 := REAL#30.0;
CamTable.SlavePosition0 := REAL#0.0;
CamTable.SlavePosition1 := REAL#5.0;
CamTable.SlavePosition2 := REAL#15.0;
CamTable.SlavePosition3 := REAL#30.0;
Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
SelectCam(Master := Master, Slave := Slave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
SelectCam(Master := Master, Slave := Slave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
GearInPos(Master := Master, Slave := Slave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearIn.Active);
ASSERT_TRUE(GearInPos.Busy);
ASSERT_FALSE(GearInPos.Active);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#51, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
GearInPos(Master := Master, Slave := Slave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearIn.CommandAborted);
ASSERT_FALSE(GearIn.Busy);
ASSERT_TRUE(GearInPos.CommandAborted);
ASSERT_FALSE(GearInPos.Busy);
ASSERT_TRUE(CamIn.Active);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_a_new_execute_starts_a_new_coupling_without_feedback_for_the_old
(* PLCopen Part 1 v2.0 §2.4.1: 'the falling edge of Execute does not stop or even influence the
   execution', and 'If an instance of a FB receives a new execute before it finished ..., the FB
   won't return any feedback, like Done or CommandAborted, for the previous action'; §4.5 Note 2: a
   consecutive MC_GearIn changes the ratio without MC_GearOut. Ratio 1/1 to master 10 (slave 10),
   then a new Execute with ratio 3/1 couples from there: master 12 -> slave 10 + (12 - 10) * 3 = 16.
   Catches a coupling stopped by Execute FALSE, CommandAborted reported for the old command, and the
   new ratio not applied. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    MoveMaster : MC_MoveAbsolute;
    GearIn : MC_GearIn;
    ReadSlave : MC_ReadActualPosition;
END_VAR

Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.Busy);
ASSERT_TRUE(GearIn.Active);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#10.0);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#3, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.Busy);
ASSERT_TRUE(GearIn.Active);
ASSERT_FALSE(GearIn.CommandAborted);
ASSERT_FALSE(GearIn.Error);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#12.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#3, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(GearIn.CommandAborted);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#16.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_a_new_execute_frees_the_record_of_the_command_it_ends
(* PLCopen Part 1 v2.0 §2.4.1: a new Execute gets no feedback for the previous action, so the block
   frees the record of the command it aborts. Three new Executes (mcAborting) each end the block's
   previous coupling; then an axis error (16#7001) takes the slave to ErrorStop, which MC_GearOut's
   next call sees, and MC_Reset clears the error before MC_GearIn's next call. The coupling must
   still end with Error and 16#7001 from its record: had the three old records stayed, the table
   would be full, the record lost, and the block would read the cleared error and report
   CommandAborted. Catches a new Execute that leaves its previous command's record behind. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    Seed : TRUST_MOTION_TestAxisSeed;
    ResetSlave : MC_Reset;
    GearIn : MC_GearIn;
    GearOut : MC_GearOut;
    SlaveStatus : MC_ReadStatus;
END_VAR

Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.Active);
GearIn(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.Active);
ASSERT_FALSE(GearIn.CommandAborted);
GearIn(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.Active);
ASSERT_FALSE(GearIn.CommandAborted);
GearIn(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.Active);
ASSERT_FALSE(GearIn.CommandAborted);
Seed(Axis := Slave, ResetDefaults := FALSE, ApplyAxisError := TRUE, AxisErrorID := WORD#16#7001);
GearOut(Slave := Slave, Execute := FALSE);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.ErrorStop);
ResetSlave(Axis := Slave, Execute := TRUE);
ASSERT_TRUE(ResetSlave.Done);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.Standstill);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.Error);
ASSERT_TRUE(GearIn.ErrorID = WORD#16#7001);
ASSERT_FALSE(GearIn.CommandAborted);
ASSERT_FALSE(GearIn.Busy);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_a_lost_abort_record_still_ends_the_command
(* PLCopen Part 1 v2.0 §2.4.1: while Execute is TRUE one of Busy, Done, Error and CommandAborted is
   TRUE. Three times, a new Execute queues a command behind the block's previous one, which
   MC_GearOut then ends: no block reports these, so their three records fill the table. A power off
   then ends the active coupling with no record left; the block still ends it with CommandAborted.
   Catches a block left with every output FALSE while Execute is TRUE. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    GearA : MC_GearIn;
    GearOut : MC_GearOut;
END_VAR

Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
GearA(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearA.Active);
GearA(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
GearA(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearA.Busy);
ASSERT_FALSE(GearA.Active);
GearOut(Slave := Slave, Execute := TRUE);
ASSERT_TRUE(GearOut.Done);
GearOut(Slave := Slave, Execute := FALSE);
GearA(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearA.Active);
GearA(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
GearA(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearA.Busy);
ASSERT_FALSE(GearA.Active);
GearOut(Slave := Slave, Execute := TRUE);
ASSERT_TRUE(GearOut.Done);
GearOut(Slave := Slave, Execute := FALSE);
GearA(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearA.Active);
GearA(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
GearA(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearA.Busy);
ASSERT_FALSE(GearA.Active);
GearOut(Slave := Slave, Execute := TRUE);
ASSERT_TRUE(GearOut.Done);
GearOut(Slave := Slave, Execute := FALSE);
GearA(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearA.Active);
PowerSlave(Axis := Slave, Enable := FALSE);
GearA(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearA.CommandAborted);
ASSERT_FALSE(GearA.Busy);
ASSERT_FALSE(GearA.Error);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_a_refused_new_execute_leaves_the_old_coupling_moving_the_slave
(* PLCopen Part 1 v2.0 §2.4.1: 'If an instance of a FB receives a new execute before it finished ...,
   the FB won't return any feedback, like Done or CommandAborted, for the previous action'; a new
   command that is refused does not end the previous one, which goes on. One master drives three
   slaves: MC_GearIn at 2/1 from master 0 and slave 0; MC_GearInPos syncing at master 20 to slave
   100 at 1/1, its start distance 5; MC_CamIn on the cam that maps master 0, 10, 20, 30 to slave 0,
   5, 15, 30, in sync from master 10. At master 10 the gear slave is at 20, the GearInPos slave
   still at 0 and the cam slave at 5. A new Execute of each block with the unsupported buffer mode
   mcBlendingLow ends in Error 16#0500 without Busy or Active, and each old coupling goes on: at
   master 20 the gear slave is at 40, the GearInPos slave at 100 and the cam slave at 15, each in
   SynchronizedMotion, while the blocks show none of InGear, StartSync or InSync; after Execute
   falls the gear slave follows to 50 at master 25. Catches a coupling that stops following its
   master once its block reports a new command, and a refused command reported with Busy or
   Active. *)
VAR
    Master : AXIS_REF;
    GearSlave : AXIS_REF;
    PosSlave : AXIS_REF;
    CamSlave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerGear : MC_Power;
    PowerPos : MC_Power;
    PowerCam : MC_Power;
    MoveMaster : MC_MoveAbsolute;
    CamTable : MC_CAM_REF;
    Select : MC_CamTableSelect;
    GearIn : MC_GearIn;
    GearInPos : MC_GearInPos;
    CamIn : MC_CamIn;
    ReadGear : MC_ReadActualPosition;
    ReadPos : MC_ReadActualPosition;
    ReadCam : MC_ReadActualPosition;
    GearStatus : MC_ReadStatus;
    PosStatus : MC_ReadStatus;
    CamStatus : MC_ReadStatus;
END_VAR

CamTable.CamId := UINT#81;
CamTable.NumberOfPairs := UINT#4;
CamTable.IsAbsolute := TRUE;
CamTable.MasterPosition0 := REAL#0.0;
CamTable.MasterPosition1 := REAL#10.0;
CamTable.MasterPosition2 := REAL#20.0;
CamTable.MasterPosition3 := REAL#30.0;
CamTable.SlavePosition0 := REAL#0.0;
CamTable.SlavePosition1 := REAL#5.0;
CamTable.SlavePosition2 := REAL#15.0;
CamTable.SlavePosition3 := REAL#30.0;
Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
GearSlave.AxisId := UDINT#2;
GearSlave.InternalIndex := UINT#2;
PosSlave.AxisId := UDINT#3;
PosSlave.InternalIndex := UINT#3;
CamSlave.AxisId := UDINT#4;
CamSlave.InternalIndex := UINT#4;
PowerMaster(Axis := Master, Enable := TRUE);
PowerGear(Axis := GearSlave, Enable := TRUE);
PowerPos(Axis := PosSlave, Enable := TRUE);
PowerCam(Axis := CamSlave, Enable := TRUE);
Select(Master := Master, Slave := CamSlave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
Select(Master := Master, Slave := CamSlave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
ASSERT_TRUE(Select.Done);
GearIn(Master := Master, Slave := GearSlave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearInPos(Master := Master, Slave := PosSlave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
CamIn(Master := Master, Slave := CamSlave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#81, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.Active);
ASSERT_TRUE(GearInPos.Active);
ASSERT_TRUE(CamIn.Active);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := GearSlave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearInPos(Master := Master, Slave := PosSlave, Execute := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
CamIn(Master := Master, Slave := CamSlave, Execute := FALSE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#81, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadGear(Axis := GearSlave, Enable := TRUE);
ASSERT_TRUE(ReadGear.Position = REAL#20.0);
ReadPos(Axis := PosSlave, Enable := TRUE);
ASSERT_TRUE(ReadPos.Position = REAL#0.0);
ReadCam(Axis := CamSlave, Enable := TRUE);
ASSERT_TRUE(ReadCam.Position = REAL#5.0);
GearIn(Master := Master, Slave := GearSlave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
GearInPos(Master := Master, Slave := PosSlave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
CamIn(Master := Master, Slave := CamSlave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#81, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_TRUE(GearIn.Error);
ASSERT_TRUE(GearIn.ErrorID = WORD#16#0500);
ASSERT_FALSE(GearIn.Busy);
ASSERT_FALSE(GearIn.Active);
ASSERT_FALSE(GearIn.CommandAborted);
ASSERT_TRUE(GearInPos.Error);
ASSERT_TRUE(GearInPos.ErrorID = WORD#16#0500);
ASSERT_FALSE(GearInPos.Busy);
ASSERT_FALSE(GearInPos.Active);
ASSERT_TRUE(CamIn.Error);
ASSERT_TRUE(CamIn.ErrorID = WORD#16#0500);
ASSERT_FALSE(CamIn.Busy);
ASSERT_FALSE(CamIn.Active);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := GearSlave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
GearInPos(Master := Master, Slave := PosSlave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
CamIn(Master := Master, Slave := CamSlave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#81, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_TRUE(GearIn.Error);
ASSERT_FALSE(GearIn.Busy);
ASSERT_FALSE(GearIn.InGear);
ASSERT_FALSE(GearInPos.StartSync);
ASSERT_FALSE(GearInPos.InSync);
ASSERT_FALSE(CamIn.InSync);
ReadGear(Axis := GearSlave, Enable := TRUE);
ASSERT_TRUE(ReadGear.Position = REAL#40.0);
ReadPos(Axis := PosSlave, Enable := TRUE);
ASSERT_TRUE(ReadPos.Position = REAL#100.0);
ReadCam(Axis := CamSlave, Enable := TRUE);
ASSERT_TRUE(ReadCam.Position = REAL#15.0);
GearStatus(Axis := GearSlave, Enable := TRUE);
ASSERT_TRUE(GearStatus.SynchronizedMotion);
PosStatus(Axis := PosSlave, Enable := TRUE);
ASSERT_TRUE(PosStatus.SynchronizedMotion);
CamStatus(Axis := CamSlave, Enable := TRUE);
ASSERT_TRUE(CamStatus.SynchronizedMotion);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#25.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := GearSlave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(GearIn.Error);
ASSERT_FALSE(GearIn.Busy);
ASSERT_FALSE(GearIn.CommandAborted);
ReadGear(Axis := GearSlave, Enable := TRUE);
ASSERT_TRUE(ReadGear.Position = REAL#50.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_a_buffered_coupling_its_block_no_longer_reports_still_starts_and_moves_the_slave
(* PLCopen Part 1 v2.0 §2.4.1 (no feedback for the previous action, which a refused command does not
   end) and Table 4 (a command buffered behind MC_MoveAbsolute starts at its Done). The slave moves
   to 30; MC_GearIn at 1/1, buffered, waits Busy. A new Execute of MC_GearIn with mcBlendingLow is
   refused (16#0500), and the buffered gearing stays the block's to move: at the move's Done it
   starts from master 0 and slave 30, the slave in SynchronizedMotion, and master 10 puts the slave
   at 30 + 10 = 40. Catches a buffered coupling that starts without its block and leaves the slave
   standing. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    MoveMaster : MC_MoveAbsolute;
    MoveSlave : MC_MoveAbsolute;
    GearIn : MC_GearIn;
    ReadSlave : MC_ReadActualPosition;
    SlaveStatus : MC_ReadStatus;
END_VAR

Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
MoveSlave(Axis := Slave, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearIn.Busy);
ASSERT_FALSE(GearIn.Active);
GearIn(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_TRUE(GearIn.Error);
ASSERT_TRUE(GearIn.ErrorID = WORD#16#0500);
ASSERT_FALSE(GearIn.Busy);
MoveSlave(Axis := Slave, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveSlave.Done);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ASSERT_FALSE(GearIn.Busy);
ASSERT_FALSE(GearIn.Active);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.SynchronizedMotion);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#30.0);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBlendingLow);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#40.0);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_a_block_moves_only_the_couplings_it_started
(* PLCopen Part 1 v2.0 MC_GearInPos: StartSync is set when the master reaches MasterSyncPosition -
   MasterStartDistance; a block reports and moves the command it issued. MC_GearInPos syncs at
   master 20 to slave 100 at 1/1 with start distance 5; an MC_GearIn on the same axes that has no
   command is called before it in every cycle. At master 15 MC_GearInPos shows StartSync, at master
   20 InSync with the slave at 100, and at master 26 the slave is at 106. Catches a block that moves
   a coupling another block started and so takes that block's StartSync. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    MoveMaster : MC_MoveAbsolute;
    Idle : MC_GearIn;
    GearInPos : MC_GearInPos;
    ReadSlave : MC_ReadActualPosition;
END_VAR

Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
Idle(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearInPos(Master := Master, Slave := Slave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearInPos.Active);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#15.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Idle(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearInPos(Master := Master, Slave := Slave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearInPos.StartSync);
ASSERT_FALSE(GearInPos.InSync);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#15.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Idle(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearInPos(Master := Master, Slave := Slave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_FALSE(GearInPos.StartSync);
ASSERT_TRUE(GearInPos.InSync);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#100.0);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#20.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#26.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
Idle(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearInPos(Master := Master, Slave := Slave, Execute := TRUE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#20.0, SlaveSyncPosition := REAL#100.0, SyncMode := MC_SYNC_MODE#mcCatchUp, MasterStartDistance := REAL#5.0, Velocity := REAL#5.0, Acceleration := REAL#2.0, Deceleration := REAL#2.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#106.0);
ASSERT_FALSE(Idle.Busy);
ASSERT_FALSE(Idle.Error);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_a_buffered_coupling_ends_when_the_slaves_buffer_is_cleared
(* PLCopen Part 1 v2.0 §2.4.2: 'A command in a non-buffered mode acts immediately, even if this
   interrupts another motion. The buffer is cleared.' A coupling buffered behind a move is in the
   slave's buffer. MC_GearIn at 1/1, buffered behind the slave's move to 30, waits Busy; a second
   move to 50, aborting, ends the first (CommandAborted) and clears the buffer, so MC_GearIn reports
   CommandAborted; after the second move's Done the slave stands at 50, in Standstill, while the
   master moves to 10. On a second pair of axes MC_Stop clears the buffer the same way (§3.3: 'It
   aborts any ongoing Function Block execution'): the buffered MC_GearIn reports
   CommandAborted, and after the stop's release the slave is in Standstill, not SynchronizedMotion.
   Catches a buffered coupling that outlives the command that cleared its buffer and couples the
   slave later. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    MasterB : AXIS_REF;
    SlaveB : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    PowerMasterB : MC_Power;
    PowerSlaveB : MC_Power;
    MoveMaster : MC_MoveAbsolute;
    MoveSlave : MC_MoveAbsolute;
    MoveSlaveAgain : MC_MoveAbsolute;
    MoveSlaveB : MC_MoveAbsolute;
    StopB : MC_Stop;
    GearIn : MC_GearIn;
    GearInB : MC_GearIn;
    ReadSlave : MC_ReadActualPosition;
    SlaveStatus : MC_ReadStatus;
    StatusB : MC_ReadStatus;
END_VAR

Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
MasterB.AxisId := UDINT#3;
MasterB.InternalIndex := UINT#3;
SlaveB.AxisId := UDINT#4;
SlaveB.InternalIndex := UINT#4;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
PowerMasterB(Axis := MasterB, Enable := TRUE);
PowerSlaveB(Axis := SlaveB, Enable := TRUE);
MoveSlave(Axis := Slave, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearIn.Busy);
ASSERT_FALSE(GearIn.Active);
MoveSlaveAgain(Axis := Slave, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#50.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveSlave(Axis := Slave, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveSlave.CommandAborted);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearIn.CommandAborted);
ASSERT_FALSE(GearIn.Busy);
ASSERT_FALSE(GearIn.Error);
MoveSlaveAgain(Axis := Slave, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#50.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(MoveSlaveAgain.Done);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(GearIn.Busy);
ASSERT_FALSE(GearIn.Active);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#50.0);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.Standstill);
ASSERT_FALSE(SlaveStatus.SynchronizedMotion);

MoveSlaveB(Axis := SlaveB, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearInB(Master := MasterB, Slave := SlaveB, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearInB.Busy);
StopB(Axis := SlaveB, Execute := TRUE, Deceleration := REAL#10.0, Jerk := REAL#0.0);
ASSERT_TRUE(StopB.Done);
GearInB(Master := MasterB, Slave := SlaveB, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearInB.CommandAborted);
ASSERT_FALSE(GearInB.Busy);
StopB(Axis := SlaveB, Execute := FALSE, Deceleration := REAL#10.0, Jerk := REAL#0.0);
GearInB(Master := MasterB, Slave := SlaveB, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(GearInB.Busy);
StatusB(Axis := SlaveB, Enable := TRUE);
ASSERT_TRUE(StatusB.Standstill);
ASSERT_FALSE(StatusB.SynchronizedMotion);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_a_coupled_slave_stays_inside_its_software_limits
(* PLCopen Part 1 v2.0 parameters SWLimitPos, SWLimitNeg, EnableLimitPos and EnableLimitNeg (R/W);
   truST clamps the targets of single-axis moves to the enabled limits (docs/PLCOPEN_DECISIONS.md,
   2026-04-11), and a coupling's target the same way, so no block takes the axis past them. The
   slave's limits are 100 and -10, both enabled; MC_GearIn couples it at 2/1 from master 0 and
   slave 0. Master 40 -> slave 80; master 80 -> 160, held at 100; master -20 -> -40, held at -10;
   master 30 -> slave 60 again. Catches a coupling that drives the slave past its software
   limits. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    Constants : MC_Constants;
    WriteLimit : MC_WriteParameter;
    WriteEnable : MC_WriteBoolParameter;
    MoveMaster : MC_MoveAbsolute;
    GearIn : MC_GearIn;
    ReadSlave : MC_ReadActualPosition;
END_VAR

Constants();
Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
WriteLimit(Axis := Slave, Execute := TRUE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#100.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteLimit(Axis := Slave, Execute := FALSE, ParameterNumber := Constants.PN_SWLimitPos, Value := REAL#100.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteLimit(Axis := Slave, Execute := TRUE, ParameterNumber := Constants.PN_SWLimitNeg, Value := REAL#-10.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteLimit(Axis := Slave, Execute := FALSE, ParameterNumber := Constants.PN_SWLimitNeg, Value := REAL#-10.0, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteEnable(Axis := Slave, Execute := TRUE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteEnable(Axis := Slave, Execute := FALSE, ParameterNumber := Constants.PN_EnableLimitPos, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteEnable(Axis := Slave, Execute := TRUE, ParameterNumber := Constants.PN_EnableLimitNeg, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
WriteEnable(Axis := Slave, Execute := FALSE, ParameterNumber := Constants.PN_EnableLimitNeg, Value := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ASSERT_TRUE(GearIn.Active);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#40.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#80.0);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#40.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#80.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#100.0);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#80.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#-20.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#-10.0);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#-20.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#2, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#60.0);
ASSERT_TRUE(GearIn.Active);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_cam_and_gear_end_to_end_scenario
(* A gearing, then a cam behind it (PLCopen Part 1 v2.0 §4.3, §4.5, §4.6; periodic cam master 0, 10,
   20, 30 -> slave 0, 5, 15, 30). Ratio 1/1: master 5 -> slave 5, InGear. MC_GearOut starts the
   buffered cam from master 5; it waits for its sync position 10 with the slave at 5; master 10 ->
   slave 5, InSync; master 30, the profile's end -> slave 30 with EndOfProfile for that call only.
   Catches a cam that starts before MC_GearOut, a slave moved before the sync position, and an
   EndOfProfile that is not a pulse. *)
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    PowerMaster : MC_Power;
    PowerSlave : MC_Power;
    MoveMaster : MC_MoveAbsolute;
    CamTable : MC_CAM_REF;
    SelectCam : MC_CamTableSelect;
    GearIn : MC_GearIn;
    GearOut : MC_GearOut;
    CamIn : MC_CamIn;
    ReadSlave : MC_ReadActualPosition;
    SlaveStatus : MC_ReadStatus;
END_VAR

CamTable.CamId := UINT#61;
CamTable.NumberOfPairs := UINT#4;
CamTable.IsAbsolute := TRUE;
CamTable.MasterPosition0 := REAL#0.0;
CamTable.MasterPosition1 := REAL#10.0;
CamTable.MasterPosition2 := REAL#20.0;
CamTable.MasterPosition3 := REAL#30.0;
CamTable.SlavePosition0 := REAL#0.0;
CamTable.SlavePosition1 := REAL#5.0;
CamTable.SlavePosition2 := REAL#15.0;
CamTable.SlavePosition3 := REAL#30.0;
Master.AxisId := UDINT#1;
Master.InternalIndex := UINT#1;
Slave.AxisId := UDINT#2;
Slave.InternalIndex := UINT#2;
PowerMaster(Axis := Master, Enable := TRUE);
PowerSlave(Axis := Slave, Enable := TRUE);
SelectCam(Master := Master, Slave := Slave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
SelectCam(Master := Master, Slave := Slave, CamTable := CamTable, Execute := TRUE, Periodic := TRUE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#61, BufferMode := MC_BUFFER_MODE#mcBuffered);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#5.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
GearIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(GearIn.InGear);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#5.0);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#61, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(CamIn.Active);
GearOut(Slave := Slave, Execute := TRUE);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#61, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(CamIn.Active);
ASSERT_FALSE(CamIn.InSync);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#5.0);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#5.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#61, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(CamIn.InSync);
ASSERT_FALSE(CamIn.EndOfProfile);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#5.0);
MoveMaster(Axis := Master, Execute := FALSE, ContinuousUpdate := FALSE, Position := REAL#10.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
MoveMaster(Axis := Master, Execute := TRUE, ContinuousUpdate := FALSE, Position := REAL#30.0, Velocity := REAL#10.0, Acceleration := REAL#0.0, Deceleration := REAL#0.0, Jerk := REAL#0.0, Direction := MC_DIRECTION#mcCurrentDirection, BufferMode := MC_BUFFER_MODE#mcAborting);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#61, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_TRUE(CamIn.InSync);
ASSERT_TRUE(CamIn.EndOfProfile);
ReadSlave(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(ReadSlave.Position = REAL#30.0);
SlaveStatus(Axis := Slave, Enable := TRUE);
ASSERT_TRUE(SlaveStatus.SynchronizedMotion);
CamIn(Master := Master, Slave := Slave, Execute := TRUE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#10.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#61, BufferMode := MC_BUFFER_MODE#mcBuffered);
ASSERT_FALSE(CamIn.EndOfProfile);
ASSERT_TRUE(CamIn.InSync);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_public_surface_resolves
VAR
    Master : AXIS_REF;
    Slave : AXIS_REF;
    CamTable : MC_CAM_REF;
    SelectCam : MC_CamTableSelect;
    CamIn : MC_CamIn;
    CamOut : MC_CamOut;
    GearIn : MC_GearIn;
    GearOut : MC_GearOut;
    GearInPos : MC_GearInPos;
END_VAR

Master.AxisId := UDINT#5;
Master.InternalIndex := UINT#5;
Slave.AxisId := UDINT#6;
Slave.InternalIndex := UINT#6;
CamTable.CamId := UINT#6;
CamTable.NumberOfPairs := UINT#1;
CamTable.IsAbsolute := TRUE;
CamTable.MasterPosition0 := REAL#0.0;
CamTable.SlavePosition0 := REAL#0.0;
SelectCam(Master := Master, Slave := Slave, CamTable := CamTable, Execute := FALSE, Periodic := FALSE, MasterAbsolute := TRUE, SlaveAbsolute := TRUE, ExecutionMode := MC_EXECUTION_MODE#mcImmediately);
CamIn(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, MasterOffset := REAL#0.0, SlaveOffset := REAL#0.0, MasterScaling := REAL#1.0, SlaveScaling := REAL#1.0, MasterStartDistance := REAL#0.0, MasterSyncPosition := REAL#0.0, StartMode := MC_START_MODE#mcAbsolute, MasterValueSource := MC_SOURCE#mcSetValue, CamTableID := UINT#0, BufferMode := MC_BUFFER_MODE#mcAborting);
CamOut(Slave := Slave, Execute := FALSE);
GearIn(Master := Master, Slave := Slave, Execute := FALSE, ContinuousUpdate := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);
GearOut(Slave := Slave, Execute := FALSE);
GearInPos(Master := Master, Slave := Slave, Execute := FALSE, RatioNumerator := INT#1, RatioDenominator := UINT#1, MasterValueSource := MC_SOURCE#mcSetValue, MasterSyncPosition := REAL#0.0, SlaveSyncPosition := REAL#0.0, SyncMode := MC_SYNC_MODE#mcShortest, MasterStartDistance := REAL#0.0, Velocity := REAL#1.0, Acceleration := REAL#1.0, Deceleration := REAL#1.0, Jerk := REAL#1.0, BufferMode := MC_BUFFER_MODE#mcAborting);

ASSERT_FALSE(SelectCam.Done);
ASSERT_FALSE(CamIn.Active);
ASSERT_FALSE(CamOut.Done);
ASSERT_FALSE(GearIn.Active);
ASSERT_FALSE(GearOut.Done);
ASSERT_FALSE(GearInPos.Active);
END_TEST_PROGRAM

TEST_PROGRAM plcopen_motion_synchronization_sync_types_resolve
VAR
    StartAbsolute : MC_START_MODE;
    StartRelative : MC_START_MODE;
    StartRampIn : MC_START_MODE;
    SyncShortest : MC_SYNC_MODE;
    SyncCatchUp : MC_SYNC_MODE;
    SyncSlowDown : MC_SYNC_MODE;
END_VAR

StartAbsolute := MC_START_MODE#mcAbsolute;
StartRelative := MC_START_MODE#mcRelative;
StartRampIn := MC_START_MODE#mcRampIn;
SyncShortest := MC_SYNC_MODE#mcShortest;
SyncCatchUp := MC_SYNC_MODE#mcCatchUp;
SyncSlowDown := MC_SYNC_MODE#mcSlowDown;

ASSERT_TRUE(StartAbsolute <> StartRelative);
ASSERT_TRUE(StartRampIn = MC_START_MODE#mcRampIn);
ASSERT_TRUE(SyncShortest <> SyncCatchUp);
ASSERT_TRUE(SyncSlowDown = MC_SYNC_MODE#mcSlowDown);
END_TEST_PROGRAM
