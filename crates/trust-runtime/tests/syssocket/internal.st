(* A program that calls the layer's own functions on a slot of the kind a test names, so that a test
   reaches what no SysSock call of a program reaches (specification 49 §14 item 3, "A slot that a
   function cannot take"). Each scan it gives slot `slot` the kind `kindNo` (0 free, 1 stream, 2
   datagram, 3 listener, 4 waiting), empties the slot's words and count of refusals, sets the
   count of writes the layer has taken to one more than the block has had, so that Intake has a
   write to take, and then calls the function that `cmd` names once: 1 Writes, 2 Invoke, 3
   Intake, 4 ReadReady, 5 WriteReady. Another `cmd` calls none. The answer is left in `wrote` for
   Writes, and in `answer` for the others. *)
USING SysSocket;

PROGRAM Main
VAR
    cmd : INT;
    slot : INT := 1;
    kindNo : INT;
    wrote : UDINT;
    answer : BOOL;
END_VAR
    CASE kindNo OF
        1: Info[slot].Kind := SlotKind#Stream;
        2: Info[slot].Kind := SlotKind#Datagram;
        3: Info[slot].Kind := SlotKind#Listener;
        4: Info[slot].Kind := SlotKind#Waiting;
    ELSE
        Info[slot].Kind := SlotKind#Free;
    END_CASE;
    Info[slot].Seen := Writes(slot) + 1;
    Info[slot].LastError := '';
    Info[slot].Refusals := 0;
    wrote := 0;
    answer := FALSE;
    CASE cmd OF
        1: wrote := Writes(slot);
        2: answer := Invoke(slot, FALSE, 0);
        3: answer := Intake(slot);
        4: answer := ReadReady(slot);
        5: answer := WriteReady(slot);
    ELSE
        answer := FALSE;
    END_CASE;
END_PROGRAM
