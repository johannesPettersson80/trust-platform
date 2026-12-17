(* FB_FrameReader reads the frame of a weighing terminal from the bytes a line delivered, as CODESYS
   code reads a buffer: through a pointer to its first byte. A frame is
     byte 0       16#02, the start byte
     byte 1       n, the number of data bytes
     bytes 2..    the n data bytes
     byte 2 + n   the check byte: the length byte and the data bytes added up, modulo 256 *)
FUNCTION_BLOCK FB_FrameReader
VAR_INPUT
    pData : POINTER TO BYTE;          (* the first byte the line delivered; 0 when it delivered nothing *)
    uxLen : __UXINT;                  (* how many bytes it delivered *)
END_VAR
VAR_OUTPUT
    xwErrors : __XWORD;               (* one bit for each fault found; 0 for a good frame *)
    uxCount : __UXINT;                (* the number of data bytes the frame says it holds *)
    uxChecksum : __UXINT;             (* the length byte and the data bytes added up, modulo 256 *)
    byLast : BYTE;                    (* the last data byte *)
END_VAR
VAR
    pCheck : POINTER TO BYTE;         (* the check byte, which closes the frame *)
    xiBack : __XINT;
END_VAR

xwErrors := 0;
uxCount := 0;
uxChecksum := 0;
byLast := 0;

IF pData = 0 THEN
    xwErrors := 16#01;                (* bit 0: the line delivered nothing *)
    RETURN;
END_IF;
IF pData[0] <> 16#02 THEN
    xwErrors := xwErrors OR 16#02;    (* bit 1: the start byte is wrong *)
END_IF;
uxCount := TO___UXINT(BYTE_TO_USINT(pData[1]));
IF uxCount + 3 > uxLen THEN
    xwErrors := xwErrors OR 16#04;    (* bit 2: the line stopped before the frame's end *)
    RETURN;
END_IF;

(* pCheck points at the check byte. The bytes before it are read back from it: pCheck[-1] is the
   last data byte and pCheck[-n - 1] the length byte. *)
pCheck := ADR(pData[uxCount + 2]);
byLast := pCheck[-1];
FOR xiBack := 1 TO TO___XINT(uxCount) + 1 DO
    uxChecksum := uxChecksum + TO___UXINT(BYTE_TO_USINT(pCheck[-xiBack]));
END_FOR;
uxChecksum := uxChecksum MOD 256;
IF uxChecksum <> TO___UXINT(BYTE_TO_USINT(pCheck[0])) THEN
    xwErrors := xwErrors OR 16#08;    (* bit 3: the check byte is wrong *)
END_IF;
END_FUNCTION_BLOCK
