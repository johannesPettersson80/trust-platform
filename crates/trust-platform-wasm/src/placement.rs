//! Where a program's module lies in the instance's memory (specification 44 NX-18): its data, at
//! the alignment it asks for and at least 16 bytes, and the task stack above it. The checks of the
//! module itself are the core's (`trust_runtime_core::native::wasm_module`), which the build runs
//! too.

use trust_runtime_core::native::wasm_module::Layout;

/// Where a program's data and stack lie in the memory the instance keeps for them: the data at the
/// first address aligned as the module asks and at least to 16 bytes, and the stack's top above the
/// data and the stack, aligned to 16 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// The address of the data, the module's `__memory_base`.
    pub data: usize,
    /// The top of the stack, the module's first `__stack_pointer`.
    pub stack_top: usize,
}

fn data_alignment(layout: &Layout) -> Option<usize> {
    usize::try_from(layout.alignment)
        .ok()
        .map(|alignment| alignment.max(16))
}

/// The bytes the instance keeps for a module of `layout` with a stack of `stack` bytes: enough for
/// [`placement`] from any address. `None` when they exceed the address space.
#[must_use]
pub fn region_bytes(layout: &Layout, stack: usize) -> Option<usize> {
    let data = usize::try_from(layout.data).ok()?;
    stack
        .checked_add(data_alignment(layout)? - 1)?
        .checked_add(15)?
        .checked_add(data)
}

/// The placement of a module of `layout` with a stack of `stack` bytes in memory that starts at
/// `start` and holds [`region_bytes`]. `None` when it exceeds the address space.
#[must_use]
pub fn placement(start: usize, layout: &Layout, stack: usize) -> Option<Placement> {
    let data = start.checked_next_multiple_of(data_alignment(layout)?)?;
    let stack_top = data
        .checked_add(usize::try_from(layout.data).ok()?)?
        .checked_add(stack)?
        .checked_next_multiple_of(16)?;
    Some(Placement { data, stack_top })
}

#[cfg(test)]
mod tests {
    use trust_runtime_core::native::wasm_module::Layout;

    use super::{placement, region_bytes, Placement};

    #[test]
    fn the_data_is_aligned_to_at_least_16_bytes_with_the_stack_above_it() {
        // Catches data placed at the module's own smaller alignment (8) where the kernel's context
        // needs 16, and a stack top that is not above the data and the whole stack.
        let small = Layout {
            data: 32,
            alignment: 8,
            table: 0,
            table_alignment: 1,
        };
        assert_eq!(
            placement(1, &small, 64),
            Some(Placement {
                data: 16,
                stack_top: 112,
            })
        );
        let wide = Layout {
            alignment: 64,
            ..small
        };
        assert_eq!(
            placement(1, &wide, 64),
            Some(Placement {
                data: 64,
                stack_top: 160,
            })
        );
        // 64 + 15 + 15 + 32 and 64 + 63 + 15 + 32: from any start, the placement fits.
        assert_eq!(region_bytes(&small, 64), Some(126));
        assert_eq!(region_bytes(&wide, 64), Some(174));
        for layout in [small, wide] {
            let region = region_bytes(&layout, 64).unwrap();
            for start in 0..128 {
                let placed = placement(start, &layout, 64).unwrap();
                assert!(placed.stack_top <= start + region, "{layout:?} {start}");
            }
        }
        assert_eq!(placement(usize::MAX - 8, &small, 64), None);
    }
}
