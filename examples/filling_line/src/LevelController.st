FUNCTION_BLOCK LevelController
VAR_INPUT
    LevelPct : REAL;
    StartCmd : BOOL;
    StopCmd : BOOL;
END_VAR
VAR_OUTPUT
    FillCmd : BOOL;
    DrainCmd : BOOL;
    Mode : LevelMode;
    Running : BOOL;
END_VAR
VAR
    Target : REAL := 70.0;
    DeadBand : REAL := 5.0;
END_VAR

// Start starts the line and Stop stops it. The line keeps running when Start is released, and
// Stop wins while both are on.
Running := (Running OR StartCmd) AND NOT StopCmd;

// While the line runs, the level decides: fill below the band around the target, drain above it,
// and neither inside it, so that filling and draining never follow each other around the target.
IF NOT Running THEN
    Mode := LevelMode#Stopped;
ELSIF LevelPct < Target - DeadBand THEN
    Mode := LevelMode#Filling;
ELSIF LevelPct > Target + DeadBand THEN
    Mode := LevelMode#Draining;
ELSE
    Mode := LevelMode#Stopped;
END_IF;

FillCmd := Mode = LevelMode#Filling;
DrainCmd := Mode = LevelMode#Draining;
END_FUNCTION_BLOCK
