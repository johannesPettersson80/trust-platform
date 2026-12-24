//! Whose the bytes of an image are, and the program that is too large, as specification 52 RC-61 has it. The
//! test that builds a project needs the toolchain of specification 44 §4.6 at `TRUST_TOOLCHAIN`.

use std::path::PathBuf;

use super::*;
use crate::bundle_builder::build_program_image;
use crate::native::Toolchain;

fn sizes(parts: &[(Owner, u64)]) -> ImageSizes {
    ImageSizes(parts.to_vec())
}

/// RC-61: a program is built as long as one chip of its target has a slot for it, and else refused with both
/// sizes, the largest slot's among them, and its parts. The last byte of the slot counts. Catches a program
/// that is refused for the smaller of two chips, one that a user can only download in vain, and a refusal
/// that does not say what takes the room.
#[test]
fn a_program_that_fits_no_slot_is_refused_with_its_parts() {
    let sizes = sizes(&[
        (Owner::Library("OSCAT".into()), 1_500),
        (Owner::Tables, 480),
        (Owner::Project, 20),
    ]);
    let refused = |needed, slots: &[(&str, u64)]| {
        let checked = sizes.check_slots(needed, slots.iter().copied());
        checked.err().map(|error| error.to_string())
    };
    let chips = [("small", 1_024), ("large", 2_048)];
    assert_eq!(refused(2_048, &chips), None);
    assert_eq!(refused(2_049, &[]), None);
    assert_eq!(
        refused(2_049, &chips).expect("refused"),
        "the program needs 2049 bytes and the program slot of the large holds 2048 (specification 52 \
         RC-61). The program's bytes:\n      1500  library OSCAT\n       480  tables of names, types \
         and statements\n        20  the project"
    );
}

/// RC-61, specification 34 Appendix H: the slot is the chip file's. The ESP32-C6 has two of 2,060 KiB,
/// 2,109,440 bytes each, inside its application region, the STM32U5A9 one region of 2,016 KiB, 2,064,384
/// bytes; a computer and a browser have none. Catches the whole application region taken for one of its two
/// slots, and a computer's program that is held to a chip's.
#[test]
fn a_chips_slot_is_that_of_its_file() {
    let sizes = sizes(&[]);
    let largest = |target| {
        let fits = |bytes| sizes.check_slot(bytes, target).is_ok();
        [2_064_384, 2_064_385, 2_109_440, 2_109_441].map(fits)
    };
    assert_eq!(largest(Target::ThumbV8mMainHf), [true, false, false, false]);
    assert_eq!(largest(Target::Rv32imac), [true, true, true, false]);
    for target in [Target::X86_64, Target::Aarch64, Target::Armv7, Target::Wasm] {
        assert_eq!(largest(target), [true; 4]);
    }
}

fn write(path: PathBuf, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::write(path, text).expect("the file");
}

/// Structured Text of a function `name` that takes some room: it adds up a table that it fills in a loop.
fn function(name: &str) -> String {
    format!(
        "FUNCTION {name} : LREAL\nVAR_INPUT\n    Seed : LREAL;\nEND_VAR\nVAR\n    \
         Table : ARRAY[0..15] OF LREAL;\n    I : INT;\nEND_VAR\n\
         FOR I := 0 TO 15 DO\n    Table[I] := SIN(Seed + INT_TO_LREAL(I)) * COS(Seed);\nEND_FOR;\n\
         FOR I := 0 TO 15 DO\n    {name} := {name} + Table[I] / (Seed + 1.0);\nEND_FOR;\nEND_FUNCTION\n"
    )
}

/// RC-61: a project with a library, built for a chip and for a browser. The parts add up to the image, the
/// project and the library each have a share, a library that the program does not use has none, `build.json`
/// says so, and what the program takes of truST's functions, the sine here, is truST's. Catches bytes that no
/// part counts, a library's functions that are counted as the project's, and an unused library in the image.
#[test]
fn the_parts_of_an_image_add_up_and_name_its_library() {
    let root = trust_test_support::unique_temp_path("image-sizes");
    write(root.join("used/src/used.st"), &function("LibraryWork"));
    write(root.join("unused/src/unused.st"), &function("IdleWork"));
    let project = root.join("project");
    write(
        project.join("trust-lsp.toml"),
        "[dependencies]\nUsed = { path = \"../used\" }\nUnused = { path = \"../unused\" }\n",
    );
    write(project.join("src/own.st"), &function("OwnWork"));
    write(
        project.join("src/main.st"),
        "PROGRAM Main\nVAR\n    A : LREAL;\n    B : LREAL;\nEND_VAR\n\
         A := OwnWork(B);\nB := LibraryWork(A) + OwnWork(A) + LibraryWork(B);\nEND_PROGRAM\n",
    );
    let toolchain = Toolchain::find().expect("TRUST_TOOLCHAIN names a toolchain");
    for target in [Target::Rv32imac, Target::Wasm] {
        let built = build_program_image(&project, &[], target, &toolchain, false, false)
            .expect("the project builds");
        let ImageSizes(parts) = &built.sizes;
        let total: u64 = parts.iter().map(|(_, bytes)| bytes).sum();
        assert_eq!(total, built.image_bytes as u64, "{parts:?}");
        let bytes = |owner: &Owner| {
            let mut parts = parts.iter();
            parts
                .find(|(part, _)| part == owner)
                .map(|(_, bytes)| *bytes)
        };
        let library = Owner::Library("Used".into());
        for owner in [&Owner::Project, &library, &Owner::Trust, &Owner::Tables] {
            assert!(bytes(owner) > Some(200), "{owner:?} in {parts:?}");
        }
        assert_eq!(bytes(&Owner::Library("Unused".into())), None, "{parts:?}");
        assert!(parts.is_sorted_by(|a, b| a.1 >= b.1), "{parts:?}");
        let json = built.json["sizes"].as_array().expect("a list");
        let named = json.iter().find(|part| part["part"] == "library");
        let named = named.expect("the library's part");
        assert_eq!(named["library"], "Used");
        assert_eq!(named["bytes"].as_u64(), bytes(&library));
    }
    std::fs::remove_dir_all(&root).expect("remove the test folder");
}
