//! Build a private copy of the real example. Only the chosen
//! control differs from the ordinary two-instance project (11 §6.8.1).

use super::project_copy::{copy_example, replace_in_file};
use super::simulator_support::{trust_runtime, Simulator};
use std::fs;
use std::path::PathBuf;
use trust_runtime_core::native::image::{Image, RetainRecord};

pub enum Control {
    Plain,
    Ordinary,
    Reversed,
    Doubled,
    Retained,
    CountOnly,
    EdgeOnly,
}

pub struct Project(PathBuf);

impl Project {
    pub fn new(control: Control) -> Self {
        let project = Self(copy_example("siemens_scl_v1"));
        let src = project.path().join("src");
        let config = src.join("Configuration.st");
        let main = src.join("Main.st");
        let first = "PROGRAM P1 WITH Cycle : Main;";
        let producer = "PROGRAM Zeta WITH Cycle : Producer;";
        let order = if matches!(control, Control::Reversed) {
            format!("{first}\n{producer}")
        } else {
            format!("{producer}\n{first}")
        };
        replace_in_file(
            &config,
            first,
            &format!("{order}\nPROGRAM P2 WITH Cycle : Main;"),
        );
        replace_in_file(
            &config,
            "END_VAR",
            "    P2.Pulse AT %IX0.1 : BOOL;\n    P2.CountNonZero AT %QX0.1 : BOOL;\nEND_VAR",
        );
        fs::write(
            src.join("Shared.st"),
            "VAR_GLOBAL
    SharedDint : DINT := 0;
END_VAR

PROGRAM Producer
SharedDint := 7;
END_PROGRAM
",
        )
        .unwrap();
        let call = "#Counter(Enable := #Pulse);";
        if matches!(control, Control::Plain) {
            replace_in_file(&main, "Total : DINT;", "Total : DINT;\n    Seen : DINT;");
            replace_in_file(&main, call, &format!("#Seen := SharedDint;\n{call}"));
            return project;
        }
        replace_in_file(
            &src.join("Shared.st"),
            "PROGRAM Producer",
            "PROGRAM Producer\nVAR\n    Calls : DINT;\nEND_VAR\nCalls := Calls + 1;",
        );
        replace_in_file(
            &main,
            "Count : DINT;",
            "Count : DINT;\n    NestedCalls : DINT;",
        );
        replace_in_file(
            &main,
            "IF #Enable",
            "#NestedCalls := #NestedCalls + 1;\nIF #Enable",
        );
        replace_in_file(
            &main,
            "Total : DINT;",
            "Total : DINT;\n    Calls : DINT;\n    Seen : DINT;",
        );
        let repeat = if matches!(control, Control::Doubled) {
            format!("\n{call}")
        } else {
            String::new()
        };
        replace_in_file(
            &main,
            call,
            &format!("#Calls := #Calls + 1;\n#Seen := SharedDint;\n{call}{repeat}"),
        );
        match control {
            Control::Retained => replace_in_file(
                &main,
                "VAR\n    Counter : FB_EdgeCounter;",
                "VAR RETAIN\n    Counter : FB_EdgeCounter;\nEND_VAR\nVAR",
            ),
            Control::CountOnly => replace_in_file(
                &main,
                "VAR_OUTPUT\n    Count : DINT;",
                "VAR_OUTPUT RETAIN\n    Count : DINT;\nEND_VAR\nVAR_OUTPUT",
            ),
            Control::EdgeOnly => replace_in_file(
                &main,
                "VAR\n    LastEnable : BOOL;",
                "VAR RETAIN\n    LastEnable : BOOL;",
            ),
            Control::Plain | Control::Ordinary | Control::Reversed | Control::Doubled => {}
        }
        project
    }

    fn path(&self) -> PathBuf {
        self.0.join("examples/siemens_scl_v1")
    }

    pub fn start(&self, retained: &[&str]) -> Simulator {
        let built = trust_runtime()
            .args(["build", "--project"])
            .arg(self.path())
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        // Check the actual keys in the built image (44 §5.10, 11 §6.7).
        // Identical counts after a restart could hide a key assigned to the
        // other instance or unintended retention of an extra field.
        let bytes = fs::read(self.path().join("program.tpi")).unwrap();
        let image = Image::parse(&bytes).unwrap();
        let keys: Vec<_> = image
            .table::<RetainRecord>()
            .unwrap()
            .iter()
            .map(|record| image.string(record.key).unwrap())
            .collect();
        let expected: Vec<_> = ["P1", "P2"]
            .into_iter()
            .flat_map(|root| {
                retained
                    .iter()
                    .map(move |member| format!("@program-instance/{root}/Counter/{member}"))
            })
            .collect();
        assert_eq!(keys, expected);
        Simulator::start(&self.path())
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
