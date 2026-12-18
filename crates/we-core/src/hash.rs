//! Stable hashing for state checks. `std`'s hasher is randomised and may change between Rust
//! releases, so it must never feed a determinism check.

pub const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
pub const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = StateHasher::new();
    h.write(bytes);
    h.finish()
}

/// Order-sensitive 64-bit FNV-1a hasher with helpers for the plain values world state is made of.
#[derive(Clone, Copy, Debug)]
pub struct StateHasher(u64);

impl Default for StateHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl StateHasher {
    pub fn new() -> Self {
        Self(FNV_OFFSET)
    }
    pub fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= *b as u64;
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }
    pub fn u8(&mut self, v: u8) {
        self.write(&[v]);
    }
    pub fn u32(&mut self, v: u32) {
        self.write(&v.to_le_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.write(&v.to_le_bytes());
    }
    pub fn i32(&mut self, v: i32) {
        self.write(&v.to_le_bytes());
    }
    pub fn i64(&mut self, v: i64) {
        self.write(&v.to_le_bytes());
    }
    /// Hashes the exact bits, so -0.0 and 0.0 differ, which is what a desync check wants.
    pub fn f32(&mut self, v: f32) {
        self.u32(v.to_bits());
    }
    pub fn str(&mut self, s: &str) {
        self.u64(s.len() as u64);
        self.write(s.as_bytes());
    }
    pub fn finish(&self) -> u64 {
        self.0
    }
}
