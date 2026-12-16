USING Comm;

(* The globals that s7.toml binds to the press's data block. The runtime reads press1_pressure,
   press1_strokes and press1_moving from the CPU before each scan, and writes press1_setpoint and
   press1_start to it after each. A global named like a point with _quality added, here
   press1_pressure_quality, tells whether the point's value is good: Good, Stale (no answer yet,
   or none lately) or Error (the CPU refused the point). *)
VAR_GLOBAL
    press1_pressure : INT;
    press1_pressure_quality : S7Quality;
    press1_strokes : DINT;
    press1_moving : BOOL;
    press1_setpoint : INT;
    press1_start : BOOL;
END_VAR

(* The press cell: the operator's Go button (%IX0.1) starts the press while the CPU's pressure
   reading is good, and the press moves to 60.0 bar, 600 tenths of a bar. The press's link, whose
   name is s7: and the connection's name, shows how the connection is and raises an alarm after
   10 s without the CPU.

   The points above exchange values every cycle. The operator's Read all button (%IX0.2) asks for
   something once instead: a Comm.S7Get reads the whole 12 bytes of the press's data block into
   Block, as the CPU holds them, and the program turns the bytes into numbers. S7 keeps numbers
   with the most significant byte first, so the INT at DB10.DBW0 is Block[0] * 256 + Block[1]. A
   request that fails, for instance with the CPU off, leaves its cause in SnapshotError. *)
PROGRAM PressCell
VAR
    Go : BOOL;
    ReadAll : BOOL;
    PressLink : Link;
    Snapshot : S7Get;
    Block : ARRAY[0..11] OF BYTE;
    BlockPressure : INT;
    BlockStrokes : DINT;
    Snapshots : UDINT;
    SnapshotError : S7Error;
END_VAR
    press1_setpoint := 600;
    press1_start := Go AND press1_pressure_quality = S7Quality#Good;
    PressLink(Name := 's7:press1', AlarmDelay := T#10s);

    Snapshot(Req := ReadAll, Connection := 'press1', Address := 'DB10.DBB0', Length := 12,
             Data := Block);
    IF Snapshot.Done THEN
        BlockPressure := WORD_TO_INT(SHL(BYTE_TO_WORD(Block[0]), 8) OR BYTE_TO_WORD(Block[1]));
        BlockStrokes := DWORD_TO_DINT(SHL(BYTE_TO_DWORD(Block[2]), 24)
            OR SHL(BYTE_TO_DWORD(Block[3]), 16) OR SHL(BYTE_TO_DWORD(Block[4]), 8)
            OR BYTE_TO_DWORD(Block[5]));
        Snapshots := Snapshots + 1;
        SnapshotError := S7Error#None;
    END_IF;
    IF Snapshot.Error THEN
        SnapshotError := Snapshot.ErrorID;
    END_IF;
END_PROGRAM
