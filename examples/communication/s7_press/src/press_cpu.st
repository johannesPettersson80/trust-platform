USING Comm;

(* A simulated Siemens S7-1500, so that the example runs on one computer. It listens on 127.0.0.1,
   port 10102 (port 102, the CPU's own, may only be taken by a privileged process on Linux), and
   answers S7 communication as the CPU does: the ISO connection, setting up communication with a
   PDU size of 480 bytes, and requests to read and write the data block 10, which holds a press:

       DB10.DBW0    INT    the pressure in tenths of a bar        read
       DB10.DBD2    DINT   the strokes the press made             read
       DB10.DBW6    INT    the setpoint in tenths of a bar        written
       DB10.DBX8.0  BOOL   start                                  written
       DB10.DBX8.1  BOOL   moving                                 read

   The data block is 12 bytes long. A request for another data block is answered with the item
   error 0x0A, "object does not exist", one past the end of this block with 0x05, "address out of
   range", and data of a length the request's address does not name with 0x07, as a CPU answers
   them. While Start is set, the pressure moves toward the setpoint by 0.5 bar a scan; when Start
   is not set, it falls to 0. Each time it reaches a setpoint above 0, the press has made a
   stroke. Off (%IX0.0) switches the CPU off, and it loses its values. The program takes one
   packet in each scan. *)
PROGRAM PressCpu
VAR
    Off : BOOL;
    Server : TcpServer;
    Rx : ARRAY[0..511] OF BYTE;
    Tx : ARRAY[0..511] OF BYTE;
    TxLength : UDINT;
    Send : BOOL;
    Pending : BOOL;
    Inbox : ARRAY[0..511] OF BYTE;
    InboxLength : UDINT;
    Db10 : ARRAY[0..11] OF BYTE;
    ItemCode : ARRAY[0..19] OF UDINT;
    ItemTransport : ARRAY[0..19] OF UDINT;
    ItemCount : ARRAY[0..19] OF UDINT;
    ItemFirst : ARRAY[0..19] OF UDINT;
    ItemBit : ARRAY[0..19] OF UDINT;
    Total : UDINT;
    Kind : UDINT;
    Items : UDINT;
    Item : UDINT;
    ItemAt : UDINT;
    Out : UDINT;
    DataAt : UDINT;
    Transport : UDINT;
    Count : UDINT;
    Block : UDINT;
    Area : UDINT;
    Bits : UDINT;
    Length : UDINT;
    DataBytes : UDINT;
    Flags : UDINT;
    Mask : BYTE;
    Last : BOOL;
    Start : BOOL;
    Moving : BOOL;
    Pressure : DINT;
    Setpoint : DINT;
    Target : DINT;
    Strokes : DINT;
    Whole : UDINT;
    i : UDINT;
END_VAR
    Server(Enable := NOT Off, LocalHost := '127.0.0.1', Port := 10102, TxLength := TxLength,
           Send := Send, RxBuffer := Rx, TxBuffer := Tx);
    Send := FALSE;

    (* The bytes that came join the packet being collected. A TCP connection carries a stream:
       a packet may come in parts. *)
    IF NOT Server.Connected THEN
        InboxLength := 0;
        Pending := FALSE;
    ELSE
        IF Pending AND Server.Done THEN
            Pending := FALSE;
        END_IF;
        IF Server.Received > 0 THEN
            FOR i := 0 TO Server.Received - 1 DO
                IF InboxLength < 512 THEN
                    Inbox[InboxLength] := Rx[i];
                    InboxLength := InboxLength + 1;
                END_IF;
            END_FOR;
        END_IF;
    END_IF;

    (* A whole packet is in the inbox and the last answer has gone: answer it. TPKT gives the
       packet's length in its third and fourth bytes. *)
    IF NOT Pending AND InboxLength >= 4 THEN
        Total := BYTE_TO_UDINT(Inbox[2]) * 256 + BYTE_TO_UDINT(Inbox[3]);
        IF Total < 7 OR Total > 512 THEN
            InboxLength := 0;
        ELSIF InboxLength >= Total THEN
            TxLength := 0;
            Kind := BYTE_TO_UDINT(Inbox[5]);
            IF Kind = 16#E0 AND Total = 22 THEN
                (* The connection request: the confirm repeats it with its own references. *)
                FOR i := 0 TO 21 DO
                    Tx[i] := Inbox[i];
                END_FOR;
                Tx[5] := 16#D0;
                Tx[6] := 0;
                Tx[7] := 1;
                Tx[8] := 0;
                Tx[9] := 2;
                TxLength := 22;
            ELSIF Kind = 16#F0 AND Total >= 19 AND Inbox[7] = 16#32 THEN
                Kind := BYTE_TO_UDINT(Inbox[17]);
                Items := BYTE_TO_UDINT(Inbox[18]);
                IF Kind = 16#F0 THEN
                    (* Setting up communication: the answer takes a PDU size of 480 bytes. *)
                    Tx[0] := 3;
                    Tx[1] := 0;
                    Tx[2] := 0;
                    Tx[3] := 27;
                    Tx[4] := 2;
                    Tx[5] := 16#F0;
                    Tx[6] := 16#80;
                    Tx[7] := 16#32;
                    Tx[8] := 3;
                    Tx[9] := 0;
                    Tx[10] := 0;
                    Tx[11] := Inbox[11];
                    Tx[12] := Inbox[12];
                    Tx[13] := 0;
                    Tx[14] := 8;
                    Tx[15] := 0;
                    Tx[16] := 0;
                    Tx[17] := 0;
                    Tx[18] := 0;
                    Tx[19] := 16#F0;
                    Tx[20] := 0;
                    Tx[21] := 0;
                    Tx[22] := 1;
                    Tx[23] := 0;
                    Tx[24] := 1;
                    Tx[25] := 1;
                    Tx[26] := 16#E0;
                    TxLength := 27;
                ELSIF (Kind = 4 OR Kind = 5) AND Items >= 1 AND Items <= 20
                        AND Total >= 19 + 12 * Items THEN
                    (* Reading and writing: each item's address is 12 bytes from the 20th byte on.
                       What the CPU answers for each item is worked out first. *)
                    FOR Item := 0 TO Items - 1 DO
                        ItemAt := 19 + 12 * Item;
                        Transport := BYTE_TO_UDINT(Inbox[ItemAt + 3]);
                        Count := BYTE_TO_UDINT(Inbox[ItemAt + 4]) * 256 + BYTE_TO_UDINT(Inbox[ItemAt + 5]);
                        Block := BYTE_TO_UDINT(Inbox[ItemAt + 6]) * 256 + BYTE_TO_UDINT(Inbox[ItemAt + 7]);
                        Area := BYTE_TO_UDINT(Inbox[ItemAt + 8]);
                        Bits := (BYTE_TO_UDINT(Inbox[ItemAt + 9]) * 256 + BYTE_TO_UDINT(Inbox[ItemAt + 10])) * 256
                                + BYTE_TO_UDINT(Inbox[ItemAt + 11]);
                        ItemTransport[Item] := Transport;
                        ItemCount[Item] := Count;
                        ItemFirst[Item] := Bits / 8;
                        ItemBit[Item] := Bits MOD 8;
                        IF Area <> 16#84 OR Block <> 10 THEN
                            ItemCode[Item] := 16#0A;
                        ELSIF Transport = 1 THEN
                            IF Bits / 8 > 11 THEN
                                ItemCode[Item] := 16#05;
                            ELSE
                                ItemCode[Item] := 16#FF;
                            END_IF;
                        ELSIF Transport = 2 THEN
                            IF Count < 1 OR Bits / 8 + Count > 12 THEN
                                ItemCode[Item] := 16#05;
                            ELSE
                                ItemCode[Item] := 16#FF;
                            END_IF;
                        ELSE
                            ItemCode[Item] := 16#06;
                        END_IF;
                    END_FOR;
                    (* The answer's header: the request's number, and the length of what follows
                       the parameters, which is set below. *)
                    FOR i := 0 TO 20 DO
                        Tx[i] := 0;
                    END_FOR;
                    Tx[0] := 3;
                    Tx[4] := 2;
                    Tx[5] := 16#F0;
                    Tx[6] := 16#80;
                    Tx[7] := 16#32;
                    Tx[8] := 3;
                    Tx[11] := Inbox[11];
                    Tx[12] := Inbox[12];
                    Tx[14] := 2;
                    Tx[19] := Inbox[17];
                    Tx[20] := Inbox[18];
                    Out := 21;
                    IF Kind = 4 THEN
                        FOR Item := 0 TO Items - 1 DO
                            Last := Item = Items - 1;
                            IF ItemCode[Item] <> 16#FF THEN
                                (* The item is refused: its return code and no data. *)
                                Tx[Out] := UDINT_TO_BYTE(ItemCode[Item]);
                                Tx[Out + 1] := 0;
                                Tx[Out + 2] := 0;
                                Tx[Out + 3] := 0;
                                Out := Out + 4;
                            ELSIF ItemTransport[Item] = 1 THEN
                                (* A bit: return code, transport size 3, length 1 bit, the bit. *)
                                Tx[Out] := 16#FF;
                                Tx[Out + 1] := 3;
                                Tx[Out + 2] := 0;
                                Tx[Out + 3] := 1;
                                Tx[Out + 4] := UDINT_TO_BYTE(BYTE_TO_UDINT(SHR(Db10[ItemFirst[Item]], ItemBit[Item])) MOD 2);
                                Out := Out + 5;
                                IF NOT Last THEN
                                    Tx[Out] := 0;
                                    Out := Out + 1;
                                END_IF;
                            ELSE
                                (* Bytes: return code, transport size 4, length in bits, the bytes. *)
                                Tx[Out] := 16#FF;
                                Tx[Out + 1] := 4;
                                Tx[Out + 2] := UDINT_TO_BYTE(ItemCount[Item] * 8 / 256);
                                Tx[Out + 3] := UDINT_TO_BYTE(ItemCount[Item] * 8 MOD 256);
                                FOR i := 0 TO ItemCount[Item] - 1 DO
                                    Tx[Out + 4 + i] := Db10[ItemFirst[Item] + i];
                                END_FOR;
                                Out := Out + 4 + ItemCount[Item];
                                IF ItemCount[Item] MOD 2 = 1 AND NOT Last THEN
                                    Tx[Out] := 0;
                                    Out := Out + 1;
                                END_IF;
                            END_IF;
                        END_FOR;
                    ELSE
                        (* A write request: after the parameters, each item's data follows. *)
                        Tx[14] := 2;
                        DataAt := 17 + BYTE_TO_UDINT(Inbox[13]) * 256 + BYTE_TO_UDINT(Inbox[14]);
                        FOR Item := 0 TO Items - 1 DO
                            Last := Item = Items - 1;
                            Length := BYTE_TO_UDINT(Inbox[DataAt + 2]) * 256 + BYTE_TO_UDINT(Inbox[DataAt + 3]);
                            IF Inbox[DataAt + 1] = 3 THEN
                                DataBytes := 1;
                            ELSE
                                DataBytes := Length / 8;
                            END_IF;
                            IF ItemCode[Item] = 16#FF AND ItemTransport[Item] = 2
                                    AND DataBytes <> ItemCount[Item] THEN
                                ItemCode[Item] := 16#07;
                            END_IF;
                            IF ItemCode[Item] = 16#FF THEN
                                IF ItemTransport[Item] = 1 THEN
                                    Mask := SHL(BYTE#1, ItemBit[Item]);
                                    IF Inbox[DataAt + 4] <> 0 THEN
                                        Db10[ItemFirst[Item]] := Db10[ItemFirst[Item]] OR Mask;
                                    ELSE
                                        Db10[ItemFirst[Item]] := Db10[ItemFirst[Item]] AND NOT Mask;
                                    END_IF;
                                ELSE
                                    FOR i := 0 TO DataBytes - 1 DO
                                        Db10[ItemFirst[Item] + i] := Inbox[DataAt + 4 + i];
                                    END_FOR;
                                END_IF;
                            END_IF;
                            Tx[Out] := UDINT_TO_BYTE(ItemCode[Item]);
                            Out := Out + 1;
                            DataAt := DataAt + 4 + DataBytes;
                            IF DataBytes MOD 2 = 1 AND NOT Last THEN
                                DataAt := DataAt + 1;
                            END_IF;
                        END_FOR;
                    END_IF;
                    Tx[2] := UDINT_TO_BYTE(Out / 256);
                    Tx[3] := UDINT_TO_BYTE(Out MOD 256);
                    Tx[15] := UDINT_TO_BYTE((Out - 21) / 256);
                    Tx[16] := UDINT_TO_BYTE((Out - 21) MOD 256);
                    TxLength := Out;
                END_IF;
            END_IF;

            (* The packet leaves the inbox, and its answer is sent by the rising edge of Send at
               the next call; the block reads Tx until the send is done. *)
            FOR i := Total TO InboxLength - 1 DO
                Inbox[i - Total] := Inbox[i];
            END_FOR;
            InboxLength := InboxLength - Total;
            IF TxLength > 0 THEN
                Send := TRUE;
                Pending := TRUE;
            END_IF;
        END_IF;
    END_IF;

    (* A CPU that is off loses its values, as one does that loses its power: the data block is 0
       when it is on again, and the runtime writes the values it holds once it has connected. *)
    IF Off THEN
        FOR i := 0 TO 11 DO
            Db10[i] := 0;
        END_FOR;
        Pressure := 0;
        Strokes := 0;
        Moving := FALSE;
    END_IF;

    (* The press, from what the data block holds. *)
    Setpoint := BYTE_TO_DINT(Db10[6]) * 256 + BYTE_TO_DINT(Db10[7]);
    Start := BYTE_TO_UDINT(Db10[8]) MOD 2 = 1;
    IF Start THEN
        Target := Setpoint;
    ELSE
        Target := 0;
    END_IF;
    IF Pressure < Target THEN
        Pressure := MIN(Pressure + 5, Target);
        Moving := TRUE;
    ELSIF Pressure > Target THEN
        Pressure := MAX(Pressure - 5, Target);
        Moving := TRUE;
    ELSIF Moving THEN
        Moving := FALSE;
        IF Target > 0 THEN
            Strokes := Strokes + 1;
        END_IF;
    END_IF;

    (* And what it gives back to the data block, big-endian as S7 keeps it. *)
    Whole := DINT_TO_UDINT(Pressure);
    Db10[0] := UDINT_TO_BYTE((Whole / 256) MOD 256);
    Db10[1] := UDINT_TO_BYTE(Whole MOD 256);
    Whole := DINT_TO_UDINT(Strokes);
    Db10[2] := UDINT_TO_BYTE((Whole / 16777216) MOD 256);
    Db10[3] := UDINT_TO_BYTE((Whole / 65536) MOD 256);
    Db10[4] := UDINT_TO_BYTE((Whole / 256) MOD 256);
    Db10[5] := UDINT_TO_BYTE(Whole MOD 256);
    Flags := BYTE_TO_UDINT(Db10[8]) MOD 2;
    IF Moving THEN
        Flags := Flags + 2;
    END_IF;
    Db10[8] := UDINT_TO_BYTE(Flags);
END_PROGRAM
