(* The frame reader of a weighing terminal, written as a CODESYS program writes it. Receive puts the
   bytes of a simulated line into the receive buffer, FB_FrameReader checks the frame in it, and a
   Standard.TON raises xLineLost when the line has been silent for 2 s. *)
PROGRAM Main
VAR
    iLine : INT;                      (* what the simulated line delivers, at %IW0: see Receive *)
    abyRx : ARRAY[0..15] OF BYTE;     (* the receive buffer *)
    uxReceived : __UXINT;             (* how many bytes the line delivered this scan *)
    pFrame : POINTER TO BYTE := 0;    (* the frame in the buffer; 0 when the line delivered nothing *)
    xFramePresent : BOOL;
    reader : FB_FrameReader;
    xwErrors : __XWORD;
    uxCount : __UXINT;
    uxChecksum : __UXINT;
    byLast : BYTE;
    xFrameOk : BOOL;                  (* at %QX0.0: the frame is whole and its check byte is right *)
    silence : Standard.TON;
    xSilent : BOOL;
    xLineLost : BOOL;                 (* at %QX0.1: the line has been silent for 2 s *)
END_VAR

uxReceived := Receive(iLine := iLine, pBuffer := ADR(abyRx), uxSize := TO___UXINT(SIZEOF(abyRx)));
IF uxReceived > 0 THEN
    pFrame := ADR(abyRx);
ELSE
    pFrame := 0;
END_IF;
xFramePresent := pFrame <> 0;

reader(pData := pFrame, uxLen := uxReceived);
xwErrors := reader.xwErrors;
uxCount := reader.uxCount;
uxChecksum := reader.uxChecksum;
byLast := reader.byLast;
xFrameOk := xwErrors = 0;

xSilent := uxReceived = 0;
silence(IN := xSilent, PT := T#2s);
xLineLost := silence.Q;
END_PROGRAM
