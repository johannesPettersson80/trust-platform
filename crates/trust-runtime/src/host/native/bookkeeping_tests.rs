//! The kernel's per-program memory that the image's figure counts (specification 44 §10.4).

use super::bookkeeping;

/// The kernel's per-program memory of specification 44 §10.4, worked out by hand for 2 tasks, 168
/// statements, 10 bindings at hierarchical addresses and process images of 16 input, 8 output and
/// 32 marker bytes: 128 + 21 + 80 + 256 = 485 for the record, the tasks and the breakpoint bits
/// (the reference workload's figure), 16 + 2 * 8 + 32 = 64 for the cycle's copies of the images and
/// 10 * 8 = 80 for its copy of the hierarchical one, and for a debug image with the files
/// `src/main.st` (11 bytes) and
/// `src/vat/pasteurizer_control.st` (30 bytes) the line table: 28 * 168 = 4,704 and
/// (24 + 32) + (24 + 48) = 128 for the labels. Catches a figure that leaves out the copies a
/// cycle keeps or a debug image's line table, which a chip then lacks the memory for at the load.
#[test]
fn the_bookkeeping_counts_the_image_copies_and_a_debug_images_line_table() {
    let images = [16, 8, 32];
    assert_eq!(bookkeeping(2, 168, 10, images, None), 485 + 64 + 80);
    let labels = ["src/main.st", "src/vat/pasteurizer_control.st"];
    assert_eq!(
        bookkeeping(2, 168, 10, images, Some(&labels)),
        485 + 64 + 80 + 4_704 + 128
    );
}
