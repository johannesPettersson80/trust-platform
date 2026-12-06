### Changed

- Under the CODESYS profile `:=` into a `REFERENCE TO` copies a value into the variable the
  reference names, as CODESYS does, also when the value is another reference or a function block
  instance: `ra := rb` writes the value `rb` names into the variable `ra` names, where it rebound
  `ra`, and `rFb := fbInstance` copies the instance, where it bound the reference to it. Use `REF=`
  to rebind a reference. Two references whose base types differ, such as `REFERENCE TO INT` and
  `REFERENCE TO SINT`, stay an error, and so does a copy of a derived block into its base. A
  `REF_TO`, and every reference under the IEC rules, still rebind (specification 06 §2, rule 5).
