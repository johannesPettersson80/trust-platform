//! A retain store on a full disk, for the tests of what a save that fails does.

use super::RetainStore;
use crate::error::RuntimeError;
use crate::runtime::RetainSnapshot;

/// A store that holds no values and takes none.
#[derive(Debug)]
pub(crate) struct FullDisk;

impl RetainStore for FullDisk {
    fn load(&self) -> Result<RetainSnapshot, RuntimeError> {
        Ok(RetainSnapshot::default())
    }

    fn store(&self, _snapshot: &RetainSnapshot) -> Result<(), RuntimeError> {
        Err(RuntimeError::RetainStore("the disk is full".into()))
    }
}
