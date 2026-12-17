(* Receive stands in for the call that a serial library makes: it puts the bytes that the line
   delivered into the caller's buffer, through the pointer pBuffer, and gives how many it put there.
   The example has no hardware, so the line is simulated, and iLine says what it delivers:
     0  nothing
     1  the frame as the device sent it
     2  the frame with one bit changed on the line
     3  the frame cut short: its last byte never came *)
FUNCTION Receive : __UXINT
VAR_INPUT
    iLine : INT;
    pBuffer : POINTER TO BYTE;
    uxSize : __UXINT;                 (* how many bytes the buffer holds *)
END_VAR
VAR
    abySent : ARRAY[0..5] OF BYTE := [16#02, 3, 10, 20, 30, 63];
    uxCount : __UXINT;
    xiIndex : __XINT;
END_VAR

Receive := 0;
IF iLine < 1 OR iLine > 3 THEN
    RETURN;
END_IF;

uxCount := 6;
IF iLine = 3 THEN
    uxCount := 5;
END_IF;
IF uxCount > uxSize THEN
    RETURN;
END_IF;

FOR xiIndex := 0 TO TO___XINT(uxCount) - 1 DO
    pBuffer[xiIndex] := abySent[xiIndex];
END_FOR;
IF iLine = 2 THEN
    pBuffer[3] := pBuffer[3] XOR 16#01;
END_IF;
Receive := uxCount;
END_FUNCTION
