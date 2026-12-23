//! The words of the mesh's form.

use super::*;

/// The mesh's `publish` and `subscribe` name variables of programs: a global, a program instance's
/// variable, a member or an array element (specification 25 §12.6; the `runtime.toml` reference).
/// The form says from the user's side which way each list goes. Catches the labels "Publish topics"
/// and "Subscribe mappings" and the help "Topic patterns this runtime publishes.", which sent a
/// user looking for topics and wildcards.
#[test]
fn the_mesh_form_says_which_variables_go_and_which_come() {
    let protocols = protocols();
    let mesh = protocol(&protocols, "mesh");
    let words = |id: &str| {
        let field = field_by_id(mesh, id);
        (field.label, field.help)
    };
    assert_eq!(
        words("publish"),
        (
            "Gives to the others",
            "Variables of this program that the other runtimes can use, such as P1.LampOut."
        )
    );
    assert_eq!(
        words("subscribe"),
        (
            "Takes from the others",
            "Their variable, such as PlcB:P1.LampOut, and the variable of this program that gets \
             its value."
        )
    );
}
