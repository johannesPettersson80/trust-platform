//! The deployment record next to the project's program image (specification 34 §5.1.1, HOST-02;
//! specification 44 §10.1).
//!
//! Every tool that writes a program into a project writes its record too. A computer admits the
//! project's image by the record beside it when it loads the project, as a device admits a
//! container (specification 44 §10.2, step 1; specification 34 HOST-02), and reads its
//! `runtime.toml` and `io.toml` at each start, which the record does not bind on a computer. The
//! record itself, its identities and its admission are the shared core's
//! (`runtime_core::deployment`).

use std::io;
use std::path::Path;

use trust_runtime_core::deployment::{configuration_identity, DeploymentRecord};
use trust_runtime_core::native::program::{admit_recorded, Refusal};

use crate::error::RuntimeError;

#[path = "deployment/clients.rs"]
pub mod clients;

#[path = "deployment/configuration.rs"]
mod configuration;
pub(crate) use configuration::from_project as project_configuration;

#[path = "deployment/configuration_apply.rs"]
pub(crate) mod configuration_apply;
pub use configuration_apply::brought_by_a_download;

#[path = "deployment/install.rs"]
pub mod install;

#[path = "deployment/refusal.rs"]
pub mod refusal;

#[path = "program_store.rs"]
pub mod program_store;

/// The record's file name, next to the project's program image.
pub const DEPLOYMENT_RECORD_FILE: &str = "deployment-record.bin";

/// The configuration identity of a project: its `runtime.toml` and `io.toml`.
///
/// # Errors
///
/// A file exists but cannot be read.
pub fn project_configuration_identity(project: &Path) -> io::Result<[u8; 32]> {
    let runtime = read_optional(&project.join("runtime.toml"))?;
    let io = read_optional(&project.join("io.toml"))?;
    Ok(configuration_identity(runtime.as_deref(), io.as_deref()))
}

/// Admits the program image `image` of `project` by the deployment record beside it, when the build
/// wrote one: the record must read, name this image, ask for nothing this computer does not run
/// (specification 44 §10.2, step 1; specification 34 HOST-02) and list what the image needs (step
/// 5). Every other refusal of an image is that of its own checks as it is loaded, with their own words,
/// also for a project without a record.
///
/// # Errors
///
/// [`RuntimeError::DeploymentRecordInvalid`] for a record that does not read,
/// [`RuntimeError::DeploymentRefused`] for one that names another program, asks for more or lists
/// other needs than the image, and
/// [`RuntimeError::InvalidBundle`] for one that cannot be read.
pub fn admit_project_image(project: &Path, image: &[u8]) -> Result<(), RuntimeError> {
    let bytes = match std::fs::read(project.join(DEPLOYMENT_RECORD_FILE)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(RuntimeError::InvalidBundle(
                format!("failed to read {DEPLOYMENT_RECORD_FILE}: {error}").into(),
            ));
        }
    };
    let record = DeploymentRecord::decode(&bytes).map_err(RuntimeError::DeploymentRecordInvalid)?;
    trust_runtime_core::deployment::admit(
        &record,
        image,
        &trust_runtime_core::deployment::DeviceDescriptor::hosted(crate::components::COMPONENTS),
    )?;
    let Ok(Some(device)) = crate::native::runtime_device() else {
        return Ok(());
    };
    match admit_recorded(image, &device, &record) {
        Err(Refusal::Record(refusal)) => Err(RuntimeError::DeploymentRefused(refusal)),
        _ => Ok(()),
    }
}

/// The identity of the program files of the project folder `project`: the SHA-256 of the length
/// of its program image, the image, and the deployment record beside it (none when there is no
/// record), or `None` when the folder holds no program image. An install writes both files again,
/// so a runtime that started without the program its launch refused, which stays in the folder,
/// tells a program installed since by a change of this identity (specification 34 STATE-08).
#[must_use]
pub fn program_files_identity(project: &Path) -> Option<[u8; 32]> {
    let image = std::fs::read(project.join(crate::native::PROGRAM_IMAGE_FILE)).ok()?;
    let record = std::fs::read(project.join(DEPLOYMENT_RECORD_FILE)).unwrap_or_default();
    let length = u64::try_from(image.len()).unwrap_or(u64::MAX).to_le_bytes();
    Some(trust_runtime_core::deployment::sha256_parts([
        &length[..],
        &image,
        &record,
    ]))
}

/// The deployment record of the compiled program image `image` of `project` (specification 44
/// §10.1): the record the image's own tables give, with the configuration identity and the
/// configuration section of the project's `runtime.toml` and `io.toml`, encoded.
///
/// # Errors
///
/// The configuration files cannot be read or carry a value section 7 cannot hold, the image's
/// tables do not read, or the record cannot be encoded.
pub fn image_record(project: &Path, image: &[u8]) -> Result<Vec<u8>, RuntimeError> {
    let identity = project_configuration_identity(project).map_err(|error| {
        RuntimeError::InvalidBundle(format!("failed to read the configuration: {error}").into())
    })?;
    let mut record = DeploymentRecord::for_image(image, identity)?;
    record.configuration = configuration::from_project(project)?;
    record
        .encode()
        .map_err(RuntimeError::DeploymentRecordInvalid)
}

fn read_optional(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use trust_plc_abi::INTERFACE_VERSION;
    use trust_runtime_core::deployment::{AdmissionRefusal, Capabilities};
    use trust_runtime_core::native::image::Target;

    use super::*;

    /// Specification 44 §10.2: a project's record that requires the wall clock, which its image does not
    /// read, refuses the project at step 5, and an image built for another kernel interface is left to its
    /// own check of step 2, which tells the user to rebuild. Catches the comparison made before the
    /// image's header is checked, which names the record as the reason, and one that is not made.
    #[test]
    fn a_projects_record_is_compared_with_its_image_after_the_images_own_checks() {
        let Some(target) = Target::this_cpu() else {
            return;
        };
        let folder = trust_test_support::unique_temp_path("trust-record-comparison");
        std::fs::create_dir_all(&folder).expect("create the test folder");
        let admitted = |interface| {
            let image = install::small_image(target, interface, false, &[]);
            let mut record = DeploymentRecord::for_image(&image, [0; 32]).expect("a record");
            record.contracts.capabilities = Capabilities::WALL_CLOCK;
            let record = record.encode().expect("its bytes");
            std::fs::write(folder.join(DEPLOYMENT_RECORD_FILE), record).expect("the record");
            admit_project_image(&folder, &image)
        };
        assert_eq!(
            admitted(INTERFACE_VERSION),
            Err(RuntimeError::DeploymentRefused(
                AdmissionRefusal::OtherClock
            ))
        );
        assert_eq!(admitted(INTERFACE_VERSION + 1), Ok(()));
        std::fs::remove_dir_all(&folder).expect("remove the test folder");
    }

    #[test]
    fn the_program_files_identity_changes_with_the_image_and_with_its_record() {
        // Specification 34 STATE-08: a runtime that started without the program that its launch
        // refused counts only other program files as a program installed since. An install writes
        // the image and its record again, and a record refused at the launch (DEPLOY-04) can come
        // back with the same image. Catches an identity of the image alone, which would go on
        // refusing that image installed again with a good record, an identity that ignores the
        // image, and one for a folder that holds no program image.
        let folder = trust_test_support::unique_temp_path("trust-program-files-identity");
        std::fs::create_dir_all(&folder).expect("create the test folder");
        assert_eq!(program_files_identity(&folder), None);

        let image = folder.join(crate::native::PROGRAM_IMAGE_FILE);
        let record = folder.join(DEPLOYMENT_RECORD_FILE);
        std::fs::write(&image, b"image one").expect("write the image");
        let image_alone = program_files_identity(&folder).expect("a folder with an image");
        std::fs::write(&record, b"record one").expect("write the record");
        let first = program_files_identity(&folder).expect("a folder with an image");
        assert_ne!(first, image_alone, "the record is part of the identity");
        assert_eq!(
            program_files_identity(&folder),
            Some(first),
            "the same files"
        );

        std::fs::write(&record, b"record two").expect("write another record");
        let new_record = program_files_identity(&folder).expect("a folder with an image");
        assert_ne!(new_record, first, "the same image with another record");

        std::fs::write(&image, b"image two").expect("write another image");
        let new_image = program_files_identity(&folder).expect("a folder with an image");
        assert_ne!(new_image, new_record, "another image with the same record");

        // The image's length keeps the boundary: "ab" + "c" is not "a" + "bc".
        std::fs::write(&image, b"ab").expect("write the image");
        std::fs::write(&record, b"c").expect("write the record");
        let split_after_two = program_files_identity(&folder).expect("a folder with an image");
        std::fs::write(&image, b"a").expect("write the image");
        std::fs::write(&record, b"bc").expect("write the record");
        assert_ne!(program_files_identity(&folder), Some(split_after_two));

        std::fs::remove_file(&image).expect("remove the image");
        assert_eq!(
            program_files_identity(&folder),
            None,
            "a record alone is no program"
        );
        let _ = std::fs::remove_dir_all(&folder);
    }
}
