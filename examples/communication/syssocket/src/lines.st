(* A line is what the scale and the station say to each other: a text that ends with CR LF. TCP
   carries a stream of bytes, not lines, so LineReader collects the bytes that each call of
   SysSockRecv gave, until LF ends a line, and drops CR. *)
FUNCTION_BLOCK LineReader
VAR_INPUT
    Count : DINT;
    Clear : BOOL;
END_VAR
VAR_IN_OUT
    Bytes : ARRAY[*] OF BYTE;
END_VAR
VAR_OUTPUT
    Line : STRING[40];
    Lines : UDINT;
END_VAR
VAR
    Part : STRING[40];
    i : DINT;
END_VAR
    IF Clear THEN
        Part := '';
        Line := '';
    END_IF;
    FOR i := 0 TO Count - 1 DO
        IF Bytes[i] = 16#0A THEN
            Line := Part;
            Lines := Lines + 1;
            Part := '';
        ELSIF Bytes[i] <> 16#0D THEN
            Part := CONCAT(Part, CHAR_TO_STRING(BYTE_TO_CHAR(Bytes[i])));
        END_IF;
    END_FOR;
END_FUNCTION_BLOCK

(* The scale's answer to a load of Grams grams: the sign, the kilograms in four digits, the grams
   in three, the unit and the line's end, such as +0012.345 kg CR LF. *)
FUNCTION Reading : STRING[40]
VAR_INPUT
    Grams : INT;
END_VAR
VAR
    Load : DINT;
    Sign : STRING[1];
END_VAR
    Load := ABS(INT_TO_DINT(Grams));
    IF Grams < 0 THEN
        Sign := '-';
    ELSE
        Sign := '+';
    END_IF;
    Reading := CONCAT(Sign, RIGHT(CONCAT('000', DINT_TO_STRING(Load / 1000)), 4), '.',
                      RIGHT(CONCAT('00', DINT_TO_STRING(Load MOD 1000)), 3), ' kg$R$L');
END_FUNCTION
