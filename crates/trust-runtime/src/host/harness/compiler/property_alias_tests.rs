//! Specification 44 §5.8 and specification 39 §7 item 2 (checklist G415): the language server
//! reads the property aliases of an edited file with the program's own rule, each block's under
//! its qualified name, which is how the language server finds a block's aliases again.

use smol_str::SmolStr;
use trust_hir::project::{Project, SourceKey};

use crate::program_model::PropertyAlias;

use super::file_property_aliases;

/// `Plant.Valve`'s `Setpoint` reads and writes `Position`; `Linked` returns the `VAR_IN_OUT`
/// `Link`, which holds a reference, so it is no alias.
const VALVE: &str = "
NAMESPACE Plant
FUNCTION_BLOCK Valve
VAR
    Position : REAL;
END_VAR
VAR_IN_OUT
    Link : REAL;
END_VAR
PUBLIC PROPERTY Setpoint : REAL
GET
    Setpoint := Position;
END_GET
SET
    Position := Setpoint;
END_SET
END_PROPERTY
PUBLIC PROPERTY Linked : REAL
GET
    Linked := Link;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK
END_NAMESPACE
";

/// In another file, `BigValve`'s `Level` only reads the `Position` it inherits from
/// `Plant.Valve`, and `Twice` computes, so it is no alias; `Plain` declares no property.
const BIG_VALVE: &str = "
FUNCTION_BLOCK BigValve EXTENDS Plant.Valve
PUBLIC PROPERTY Level : REAL
GET
    Level := Position;
END_GET
END_PROPERTY
PUBLIC PROPERTY Twice : REAL
GET
    Twice := Position * 2.0;
END_GET
END_PROPERTY
END_FUNCTION_BLOCK

FUNCTION_BLOCK Plain
VAR
    Count : INT;
END_VAR
END_FUNCTION_BLOCK
";

fn alias(name: &str, member: &str, writable: bool) -> PropertyAlias {
    PropertyAlias {
        name: name.into(),
        member: member.into(),
        writable,
        hidden: false,
    }
}

#[test]
fn a_files_aliases_are_its_blocks_under_their_qualified_names() {
    let mut project = Project::new();
    let valve = project.set_source_text(SourceKey::from_virtual("valve.st"), VALVE.into());
    let big_valve =
        project.set_source_text(SourceKey::from_virtual("big_valve.st"), BIG_VALVE.into());
    // A block named without its namespace would not be found again by the language server, and
    // an alias over a VAR_IN_OUT would read a reference as a value.
    assert_eq!(
        file_property_aliases(project.database(), valve),
        vec![(
            SmolStr::new("Plant.Valve"),
            vec![alias("Setpoint", "Position", true)]
        )]
    );
    // A variable inherited from a block in another file is the block's too; a GET that computes,
    // and a block without an alias, give nothing.
    assert_eq!(
        file_property_aliases(project.database(), big_valve),
        vec![(
            SmolStr::new("BigValve"),
            vec![alias("Level", "Position", false)]
        )]
    );
}
