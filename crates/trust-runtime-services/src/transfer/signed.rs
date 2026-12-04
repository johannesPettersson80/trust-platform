//! The bytes of an image upload that its signature covers, and the work that a device that checks
//! signatures does on them between scans (specification 44 §5.11): their SHA-512, a block at a time
//! as the parts arrive, then, once the upload is complete, the verification of an image's SLH-DSA
//! signature over that hash, a step at a time. The device then checks an online change's signature
//! without hashing its image, or verifying that signature, while its program runs.

use trust_runtime_core::native::signature::{signed_end, Prehash};

/// The bytes the loop hashes in one step between scans: one SHA-512 block, which the ESP32-C6 hashes
/// in about 1.6 ms (the S5 bench of 25 October 2026: 12 µs a byte).
pub const HASH_BLOCK_BYTES: usize = 128;

/// The signed bytes of an image upload, every byte before `SIGN`, the image's last section, and the
/// work on them so far.
#[derive(Debug)]
pub(super) struct Signed {
    /// The end of the signed bytes: where `SIGN` starts.
    end: usize,
    /// The signed bytes hashed so far.
    hashed: usize,
    /// Their hash, then the verification of the SLH-DSA signature over it.
    hash: Prehash,
}

impl Signed {
    /// The signed bytes of an upload of `bytes` bytes whose first part is `first`: those of a
    /// program image before `SIGN`, which its section table places, and none of any other upload.
    pub(super) fn of(first: &[u8], bytes: usize) -> Option<Self> {
        Some(Self {
            end: signed_end(first).filter(|end| *end <= bytes)?,
            hashed: 0,
            hash: Prehash::new(),
        })
    }

    /// Takes the next step of the work on `buffer`, an upload whose first `received` bytes have
    /// arrived, complete once they are all of it: the next block, at most [`HASH_BLOCK_BYTES`], of
    /// the signed bytes that have arrived, or once the upload is complete and they are all hashed,
    /// the next step of the verification of its SLH-DSA signature ([`Prehash::verify_step`]); and
    /// returns whether there was a step.
    pub(super) fn step(&mut self, buffer: &[u8], received: usize) -> bool {
        let stop = self.end.min(received);
        if self.hashed < stop {
            let next = stop.min(self.hashed + HASH_BLOCK_BYTES);
            self.hash.update(&buffer[self.hashed..next]);
            self.hashed = next;
            return true;
        }
        received >= buffer.len() && self.hashed >= self.end && self.hash.verify_step(buffer)
    }

    /// Whether [`Self::step`] has work on an upload of `bytes` bytes whose first `received` have
    /// arrived.
    pub(super) fn work(&self, received: usize, bytes: usize) -> bool {
        self.hashed < self.end.min(received) || (received >= bytes && !self.done())
    }

    /// Whether the work is done: every signed byte hashed, and the SLH-DSA signature verified or
    /// found to be none.
    pub(super) fn done(&self) -> bool {
        self.hashed >= self.end && self.hash.verification_done()
    }

    /// The hash and the verification of the complete upload `buffer`, with the work that is left
    /// done here, which a loop never leaves.
    pub(super) fn finish(mut self, buffer: &[u8]) -> Prehash {
        while self.step(buffer, buffer.len()) {}
        self.hash
    }
}
