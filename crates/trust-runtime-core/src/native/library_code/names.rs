//! The names of what an exchange changes in the program, as a cycle trace keeps them: the variable's
//! path and its type's name (specification 44 NX-26, specification 49 §11).

use alloc::string::String;

use crate::error::RuntimeError;
use crate::native::image::Image;
use crate::native::memory::write_type_name;
use crate::native::reflect::{longest_names, write_byte_array_path};
use crate::sockets::buffer::Buffer;

/// Room for the names of one change, made for the program's longest ones when it is installed: an
/// exchange allocates nothing (specification 34 MEM-09).
#[derive(Default)]
pub struct Names {
    pub(super) path: String,
    pub(super) type_name: String,
}

impl Names {
    /// The room that the names of the program of `image` need.
    ///
    /// # Errors
    ///
    /// [`RuntimeError::InvalidBundle`] for tables that do not read.
    pub fn new(image: &Image<'_>) -> Result<Self, RuntimeError> {
        let (path, type_name) = longest_names(image)?;
        Ok(Self {
            path: String::with_capacity(path),
            type_name: String::with_capacity(type_name),
        })
    }

    /// Names the member `member` of the instance at `path`, both strings of the pool, and its type
    /// `type_index`.
    pub(super) fn member(&mut self, image: &Image<'_>, path: u32, member: u32, type_index: u32) {
        self.path.clear();
        self.path.push_str(image.string(path).unwrap_or_default());
        self.path.push('.');
        self.path.push_str(image.string(member).unwrap_or_default());
        self.of_type(image, type_index);
    }

    /// Names the variable that `buffer` is, and its type; false when no array of bytes lies there.
    pub(super) fn array(&mut self, image: &Image<'_>, buffer: &Buffer) -> bool {
        let (Ok(offset), Ok(len)) = (u32::try_from(buffer.offset), u32::try_from(buffer.len))
        else {
            return false;
        };
        let found = write_byte_array_path(image, buffer.area, offset, len, &mut self.path);
        let Ok(Some(at)) = found else {
            return false;
        };
        self.of_type(image, at.type_index);
        true
    }

    fn of_type(&mut self, image: &Image<'_>, type_index: u32) {
        self.type_name.clear();
        // A text in memory takes every write.
        let _ = write_type_name(image, type_index, &mut self.type_name);
    }
}
