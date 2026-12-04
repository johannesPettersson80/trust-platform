//! The verification of an SLH-DSA-SHA2-128s signature (FIPS 205), the post-quantum half of a
//! program image's signature of algorithm 3 (specification 44 §5.11): HashSLH-DSA with SHA-512 as
//! its pre-hash function (FIPS 205 Algorithm 25) over the internal verification (Algorithm 20).
//!
//! A verification runs in steps ([`Verification::step`]), each at most one WOTS+ chain, one FORS
//! tree or one XMSS tree's public key, about 20 SHA-256 compressions, so that a device can spread
//! it between the scans of a running program; [`verify_prehashed`] runs every step at once.

use sha2::{Digest as _, Sha256};

/// n, the bytes of a hash value of SLH-DSA-SHA2-128s (FIPS 205 Table 2).
const N: usize = 16;
/// d, the layers of the hypertree.
const LAYERS: usize = 7;
/// h', the height of one XMSS tree; the hypertree is `LAYERS * TREE_HEIGHT` = 63 high.
const TREE_HEIGHT: usize = 9;
/// a, the height of one FORS tree.
const FORS_HEIGHT: usize = 12;
/// k, the FORS trees.
const FORS_TREES: usize = 14;
/// lg_w, the bits of one Winternitz digit.
const LG_W: usize = 4;
/// w − 1, the largest Winternitz digit and the length of a WOTS+ chain.
const CHAIN_END: u32 = 15;
/// len1, the WOTS+ chains of a message.
const LEN1: usize = 32;
/// len2, the WOTS+ chains of the message's checksum.
const LEN2: usize = 3;
/// len, the WOTS+ chains of one signature.
const LEN: usize = LEN1 + LEN2;

/// The bytes of an SLH-DSA-SHA2-128s public key: PK.seed, then PK.root.
pub const PUBLIC_KEY_BYTES: usize = 2 * N;

/// The bytes of one FORS tree's part of a signature: its secret value and its authentication path.
const FORS_TREE_BYTES: usize = (FORS_HEIGHT + 1) * N;
/// Where the hypertree signature starts: after R and the FORS signature.
const HYPERTREE_OFFSET: usize = N + FORS_TREES * FORS_TREE_BYTES;
/// The bytes of one XMSS signature: a WOTS+ signature and an authentication path.
const XMSS_BYTES: usize = (LEN + TREE_HEIGHT) * N;

/// The bytes of an SLH-DSA-SHA2-128s signature: R, the FORS signature and the hypertree
/// signature, 7,856.
pub const SIGNATURE_BYTES: usize = HYPERTREE_OFFSET + LAYERS * XMSS_BYTES;

/// The DER encoding of SHA-512's object identifier, 2.16.840.1.101.3.4.2.3, which names the
/// pre-hash function in HashSLH-DSA's message (FIPS 205 Algorithm 25).
const SHA512_OID: [u8; 11] = [
    0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03,
];

/// The address types of FIPS 205 §4.2.
const WOTS_HASH: u32 = 0;
const WOTS_PK: u32 = 1;
const TREE: u32 = 2;
const FORS_TREE: u32 = 3;
const FORS_ROOTS: u32 = 4;

/// Whether `signature` is an SLH-DSA-SHA2-128s signature by `public_key`, made with HashSLH-DSA and
/// SHA-512 (FIPS 205 Algorithm 25), of the message whose SHA-512 is `digest`, with `context`.
#[must_use]
pub fn verify_prehashed(
    public_key: &[u8; PUBLIC_KEY_BYTES],
    digest: &[u8; 64],
    context: &[u8],
    signature: &[u8],
) -> bool {
    Verification::prehashed(public_key, digest, context, signature)
        .is_some_and(|verification| verification.finish(signature))
}

/// A verification under way, which [`Verification::step`] advances. It keeps no copy of the
/// signature: each step takes the signature that [`Verification::prehashed`] was given, so that a
/// chip verifies without a second buffer of 7,856 bytes, and a step given bytes of another length
/// ends the verification unverified.
#[derive(Clone)]
pub struct Verification {
    /// SHA-256 after `PK.seed || toByte(0, 64 − n)`, the first block of every F, H and T call
    /// (FIPS 205 §11.2.1).
    seeded: Sha256,
    /// PK.root, the hypertree's root that the last layer must reach.
    root: [u8; N],
    /// The tree address of the layer under way; `idx_tree` of FIPS 205 Algorithm 13.
    tree: u64,
    /// The leaf of that layer's tree that signed; `idx_leaf`.
    leaf: u32,
    /// The leaf that each FORS tree reveals, from the message's digest.
    fors_leaves: [u32; FORS_TREES],
    /// The FORS trees' roots, then the ends of the WOTS+ chains of the layer under way.
    ends: [u8; LEN * N],
    /// The Winternitz digits of the node that the layer under way signs.
    digits: [u32; LEN],
    /// The node that the layer under way signs: the FORS public key, then each layer's root.
    node: [u8; N],
    stage: Stage,
}

/// What the next step of a [`Verification`] computes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// The root of FORS tree `0`.
    ForsTree(usize),
    /// The FORS public key, from the trees' roots.
    ForsKey,
    /// The end of WOTS+ chain `chain` of layer `layer`.
    Chain { layer: usize, chain: usize },
    /// The root of layer `layer`'s XMSS tree, from its chains' ends.
    TreeRoot(usize),
    /// Done, with the result.
    Done(bool),
}

impl Verification {
    /// The verification of `signature` by `public_key` over the message whose SHA-512 is `digest`,
    /// with `context` (FIPS 205 Algorithm 25); `None` for a context longer than 255 bytes or a
    /// signature of another length, which does not verify.
    #[must_use]
    pub fn prehashed(
        public_key: &[u8; PUBLIC_KEY_BYTES],
        digest: &[u8; 64],
        context: &[u8],
        signature: &[u8],
    ) -> Option<Self> {
        let length = u8::try_from(context.len()).ok()?;
        Self::internal(
            public_key,
            &[&[1, length][..], context, &SHA512_OID[..], &digest[..]],
            signature,
        )
    }

    /// The internal verification of `signature` by `public_key` over the message M′ that
    /// `message` holds in parts (FIPS 205 Algorithm 20, lines 1 to 14); `None` for a signature of
    /// another length.
    fn internal(
        public_key: &[u8; PUBLIC_KEY_BYTES],
        message: &[&[u8]],
        signature: &[u8],
    ) -> Option<Self> {
        if signature.len() != SIGNATURE_BYTES {
            return None;
        }
        let (seed, root) = public_key.split_at(N);
        let digest = message_digest(&signature[..N], seed, root, message);
        let fors_leaves = base_2b::<FORS_TREES>(&digest[..21], FORS_HEIGHT);
        let tree = digest[21..28]
            .iter()
            .fold(0u64, |value, byte| (value << 8) | u64::from(*byte))
            & ((1 << (LAYERS * TREE_HEIGHT - TREE_HEIGHT)) - 1);
        let leaf = (u32::from(digest[28]) << 8 | u32::from(digest[29])) & ((1 << TREE_HEIGHT) - 1);
        let mut seeded = Sha256::new();
        seeded.update(seed);
        seeded.update([0u8; 64 - N]);
        let mut root_bytes = [0u8; N];
        root_bytes.copy_from_slice(root);
        Some(Self {
            seeded,
            root: root_bytes,
            tree,
            leaf,
            fors_leaves,
            ends: [0; LEN * N],
            digits: [0; LEN],
            node: [0; N],
            stage: Stage::ForsTree(0),
        })
    }

    /// Runs the next step over `signature`, the signature this verification was made with: `None`
    /// while steps remain, then whether the signature verifies.
    pub fn step(&mut self, signature: &[u8]) -> Option<bool> {
        if signature.len() != SIGNATURE_BYTES {
            self.stage = Stage::Done(false);
        }
        match self.stage {
            Stage::ForsTree(tree) => {
                let root = self.fors_root(signature, tree);
                self.ends[tree * N..(tree + 1) * N].copy_from_slice(&root);
                self.stage = if tree + 1 < FORS_TREES {
                    Stage::ForsTree(tree + 1)
                } else {
                    Stage::ForsKey
                };
            }
            Stage::ForsKey => {
                let mut address = Address::default();
                address.set_tree(self.tree);
                address.set_type_and_clear(FORS_ROOTS);
                address.set_key_pair(self.leaf);
                self.node = self.hash(&address, &[&self.ends[..FORS_TREES * N]]);
                self.begin_layer(0);
            }
            Stage::Chain { layer, chain } => {
                let end = self.chain_end(signature, layer, chain);
                self.ends[chain * N..(chain + 1) * N].copy_from_slice(&end);
                self.stage = if chain + 1 < LEN {
                    Stage::Chain {
                        layer,
                        chain: chain + 1,
                    }
                } else {
                    Stage::TreeRoot(layer)
                };
            }
            Stage::TreeRoot(layer) => {
                let root = self.tree_root(signature, layer);
                if layer + 1 < LAYERS {
                    self.node = root;
                    self.leaf = (self.tree & ((1 << TREE_HEIGHT) - 1)) as u32;
                    self.tree >>= TREE_HEIGHT;
                    self.begin_layer(layer + 1);
                } else {
                    self.stage = Stage::Done(root == self.root);
                }
            }
            Stage::Done(verified) => return Some(verified),
        }
        match self.stage {
            Stage::Done(verified) => Some(verified),
            _ => None,
        }
    }

    /// Runs every remaining step over `signature`, and returns whether the signature verifies.
    #[must_use]
    pub fn finish(mut self, signature: &[u8]) -> bool {
        loop {
            if let Some(verified) = self.step(signature) {
                return verified;
            }
        }
    }

    /// Starts layer `layer`, whose XMSS tree signs [`Self::node`] with WOTS+.
    fn begin_layer(&mut self, layer: usize) {
        self.digits = wots_digits(&self.node);
        self.stage = Stage::Chain { layer, chain: 0 };
    }

    /// The root of FORS tree `index` (FIPS 205 Algorithm 17, lines 2 to 18).
    fn fors_root(&self, signature: &[u8], index: usize) -> [u8; N] {
        let leaf = self.fors_leaves[index];
        let at = N + index * FORS_TREE_BYTES;
        let mut address = Address::default();
        address.set_tree(self.tree);
        address.set_type_and_clear(FORS_TREE);
        address.set_key_pair(self.leaf);
        address.set_tree_height(0);
        address.set_tree_index(((index as u32) << FORS_HEIGHT) | leaf);
        let node = self.hash(&address, &[&signature[at..at + N]]);
        self.climb(
            address,
            node,
            leaf,
            &signature[at + N..at + FORS_TREE_BYTES],
        )
    }

    /// The end of WOTS+ chain `chain` of layer `layer`: its value in the signature carried on to
    /// the chain's last position (FIPS 205 Algorithms 5 and 8).
    fn chain_end(&self, signature: &[u8], layer: usize, chain: usize) -> [u8; N] {
        let at = HYPERTREE_OFFSET + layer * XMSS_BYTES + chain * N;
        let mut value = [0u8; N];
        value.copy_from_slice(&signature[at..at + N]);
        let mut address = self.layer_address(layer);
        address.set_type_and_clear(WOTS_HASH);
        address.set_key_pair(self.leaf);
        address.set_chain(chain as u32);
        for position in self.digits[chain]..CHAIN_END {
            address.set_hash(position);
            value = self.hash(&address, &[&value[..]]);
        }
        value
    }

    /// The root of layer `layer`'s XMSS tree: the WOTS+ public key that the chains' ends make, then
    /// the authentication path up from the leaf that signed (FIPS 205 Algorithms 8 and 11).
    fn tree_root(&self, signature: &[u8], layer: usize) -> [u8; N] {
        let mut address = self.layer_address(layer);
        address.set_type_and_clear(WOTS_PK);
        address.set_key_pair(self.leaf);
        let node = self.hash(&address, &[&self.ends[..]]);
        address.set_type_and_clear(TREE);
        address.set_tree_index(self.leaf);
        let path = HYPERTREE_OFFSET + layer * XMSS_BYTES + LEN * N;
        self.climb(
            address,
            node,
            self.leaf,
            &signature[path..path + TREE_HEIGHT * N],
        )
    }

    /// Climbs from `node`, leaf `leaf` of a tree, to the tree's root with the authentication path
    /// `path`, one sibling a level, with `address` naming the tree (FIPS 205 Algorithm 11, lines 6
    /// to 16, and Algorithm 17, lines 8 to 17).
    fn climb(&self, mut address: Address, mut node: [u8; N], leaf: u32, path: &[u8]) -> [u8; N] {
        for (level, sibling) in path.as_chunks::<N>().0.iter().enumerate() {
            address.set_tree_height(level as u32 + 1);
            address.set_tree_index(address.tree_index() >> 1);
            node = if (leaf >> level) & 1 == 0 {
                self.hash(&address, &[&node[..], &sibling[..]])
            } else {
                self.hash(&address, &[&sibling[..], &node[..]])
            };
        }
        node
    }

    /// The address of layer `layer` of the hypertree, in the tree under way.
    fn layer_address(&self, layer: usize) -> Address {
        let mut address = Address::default();
        address.set_layer(layer as u32);
        address.set_tree(self.tree);
        address
    }

    /// F, H or T_l of the SHA2 functions of security category 1 (FIPS 205 §11.2.1): the first n
    /// bytes of SHA-256(PK.seed || toByte(0, 64 − n) || ADRSc || the parts).
    fn hash(&self, address: &Address, parts: &[&[u8]]) -> [u8; N] {
        let mut hash = self.seeded.clone();
        hash.update(address.compressed());
        for part in parts {
            hash.update(part);
        }
        let full: [u8; 32] = hash.finalize().into();
        let mut value = [0u8; N];
        value.copy_from_slice(&full[..N]);
        value
    }
}

/// H_msg of the SHA2 functions of security category 1 (FIPS 205 §11.2.1): the first m = 30 bytes
/// of MGF1-SHA-256(R || PK.seed || SHA-256(R || PK.seed || PK.root || M′)), whose first block of 32
/// bytes holds them.
fn message_digest(randomizer: &[u8], seed: &[u8], root: &[u8], message: &[&[u8]]) -> [u8; 30] {
    let mut inner = Sha256::new();
    inner.update(randomizer);
    inner.update(seed);
    inner.update(root);
    for part in message {
        inner.update(part);
    }
    let inner: [u8; 32] = inner.finalize().into();
    let mut mask = Sha256::new();
    mask.update(randomizer);
    mask.update(seed);
    mask.update(inner);
    mask.update(0u32.to_be_bytes());
    let block: [u8; 32] = mask.finalize().into();
    let mut digest = [0u8; 30];
    digest.copy_from_slice(&block[..30]);
    digest
}

/// The `COUNT` integers of `bits` bits each that `bytes` holds, the first in its first bits
/// (FIPS 205 Algorithm 4, base_2b).
fn base_2b<const COUNT: usize>(bytes: &[u8], bits: usize) -> [u32; COUNT] {
    let mut out = [0u32; COUNT];
    let mut next = bytes.iter();
    let mut held = 0usize;
    let mut total = 0u32;
    for value in &mut out {
        while held < bits {
            total = (total << 8) | u32::from(next.next().copied().unwrap_or(0));
            held += 8;
        }
        held -= bits;
        *value = (total >> held) & ((1 << bits) - 1);
        total &= (1 << held) - 1;
    }
    out
}

/// The Winternitz digits that a WOTS+ signature of `node` signs: its own, then its checksum's
/// (FIPS 205 Algorithm 8, lines 1 to 8).
fn wots_digits(node: &[u8; N]) -> [u32; LEN] {
    let message = base_2b::<LEN1>(node, LG_W);
    let checksum: u32 = message.iter().map(|digit| CHAIN_END - digit).sum();
    // Shifted so that its len2 · lg_w = 12 bits fill the top of two bytes.
    let checksum = (checksum << 4) as u16;
    let checksum = base_2b::<LEN2>(&checksum.to_be_bytes(), LG_W);
    let mut digits = [0u32; LEN];
    digits[..LEN1].copy_from_slice(&message);
    digits[LEN1..].copy_from_slice(&checksum);
    digits
}

/// An address, ADRS (FIPS 205 §4.2): eight big-endian words, the layer, three of the tree, the
/// type and three that the type gives meaning.
#[derive(Clone, Copy, Default)]
struct Address([u8; 32]);

impl Address {
    fn word(&self, index: usize) -> u32 {
        let at = index * 4;
        u32::from_be_bytes([self.0[at], self.0[at + 1], self.0[at + 2], self.0[at + 3]])
    }

    fn set_word(&mut self, index: usize, value: u32) {
        self.0[index * 4..index * 4 + 4].copy_from_slice(&value.to_be_bytes());
    }

    fn set_layer(&mut self, layer: u32) {
        self.set_word(0, layer);
    }

    fn set_tree(&mut self, tree: u64) {
        self.0[4..8].fill(0);
        self.0[8..16].copy_from_slice(&tree.to_be_bytes());
    }

    fn set_type_and_clear(&mut self, kind: u32) {
        self.set_word(4, kind);
        self.0[20..].fill(0);
    }

    fn set_key_pair(&mut self, key_pair: u32) {
        self.set_word(5, key_pair);
    }

    fn set_chain(&mut self, chain: u32) {
        self.set_word(6, chain);
    }

    fn set_tree_height(&mut self, height: u32) {
        self.set_word(6, height);
    }

    fn set_hash(&mut self, position: u32) {
        self.set_word(7, position);
    }

    fn set_tree_index(&mut self, index: u32) {
        self.set_word(7, index);
    }

    fn tree_index(&self) -> u32 {
        self.word(7)
    }

    /// ADRSc, the 22 bytes of the address that the SHA2 functions hash (FIPS 205 §11.2): the
    /// layer's last byte, the tree's last eight, the type's last byte and the last three words.
    fn compressed(&self) -> [u8; 22] {
        let mut compressed = [0u8; 22];
        compressed[0] = self.0[3];
        compressed[1..9].copy_from_slice(&self.0[8..16]);
        compressed[9] = self.0[19];
        compressed[10..].copy_from_slice(&self.0[20..]);
        compressed
    }
}

#[cfg(test)]
#[path = "slh_dsa_tests.rs"]
mod tests;
