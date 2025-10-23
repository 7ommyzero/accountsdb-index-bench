//! Cache-aligned metadata layout experiments
//! 
//! This module compares different metadata layouts to test the impact of
//! cache line alignment on hashing performance. ultimately we want to see the difference,
//! if any, when we re-arrange structs. 
//! 
//! TLDR::: WE SAW ZERO DIFFERENCE WHEN WE RAN THE BENCHMARKS. THIS LEVEL OF MICRO-OPTIMIZATION IS UNNECESSARY
//! THIS FILE IS JUST FOR RECORDS
//! 
//! 
/*Cache Line 1 (64 bytes):
┌────────────────────────────────────────────────────┐
│ lamports │ executable │ owner (32) │ pubkey (23)   │
│ (8 bytes)│ (1 byte)   │           │              │
└────────────────────────────────────────────────────┘
         9 bytes         32 bytes      23 bytes = 64

Cache Line 2 (9 bytes spill):
┌──────────┐
│ pubkey   │
│ (9 more) │
└──────────┘
*/

use blake3;

/// Original 73-byte metadata layout (crosses cache lines)
/// Layout: 64 bytes in cache line 1, 9 bytes in cache line 2
#[repr(C)]
#[derive(Debug, Clone)]
pub struct MetaOriginal73 {
    pub lamports: u64,        // 8 bytes
    pub executable: bool,     // 1 byte
    pub owner: [u8; 32],      // 32 bytes
    pub pubkey: [u8; 32],     // 32 bytes
}  // Total: 73 bytes

impl MetaOriginal73 {
    pub fn new(lamports: u64, executable: bool, owner: [u8; 32], pubkey: [u8; 32]) -> Self {
        Self {
            lamports,
            executable,
            owner,
            pubkey,
        }
    }

    /// Hash this metadata using Blake3
    pub fn hash(&self) -> blake3::Hash {
        let mut hasher = blake3::Hasher::new();
        
        // Hash in the order matching Solana's implementation
        hasher.update(&self.lamports.to_le_bytes());
        hasher.update(&[self.executable as u8]);
        hasher.update(&self.owner);
        hasher.update(&self.pubkey);
        
        hasher.finalize()
    }
}

/// 64-byte aligned metadata (fits in 1 cache line)
/// Trade-off: Hash owner and pubkey in different cache lines
#[repr(C, align(64))]
#[derive(Debug, Clone)]
pub struct MetaAligned64 {
    pub lamports: u64,        // 8 bytes
    pub executable: bool,     // 1 byte
    pub owner: [u8; 32],      // 32 bytes
    pub padding: [u8; 23],    // 23 bytes padding to reach 64
}  // Total: 64 bytes (exactly 1 cache line) next cache line will have the pubkey

impl MetaAligned64 {
    pub fn new(lamports: u64, executable: bool, owner: [u8; 32], _pubkey: [u8; 32]) -> Self {
        Self {
            lamports,
            executable,
            owner,
            padding: [0u8; 23],
        }
    }

    /// Hash this metadata - note we hash pubkey separately in benchmarks
    pub fn hash(&self, pubkey: &[u8; 32]) -> blake3::Hash {
        let mut hasher = blake3::Hasher::new();
        
        hasher.update(&self.lamports.to_le_bytes());
        hasher.update(&[self.executable as u8]);
        hasher.update(&self.owner);
        // Hash pubkey separately (passed as parameter)
        hasher.update(pubkey);
        
        hasher.finalize()
    }
}

/// 128-byte aligned metadata (fits in exactly 2 cache lines)
/// this will cost us a lot more memory, so i'm guessing this isn't ideal, but let's try it.
/// UPDATE::: ACTUALYL DOESNT MATTER! TOO MICRO
#[repr(C, align(64))]
#[derive(Debug, Clone)]
pub struct MetaAligned128 {
    // First cache line (64 bytes)
    pub lamports: u64,        // 8 bytes
    pub executable: bool,     // 1 byte
    pub padding1: [u8; 55],   // 55 bytes to fill cache line 1
    
    // Second cache line (64 bytes)
    pub owner: [u8; 32],      // 32 bytes
    pub pubkey: [u8; 32],     // 32 bytes
}  // Total: 128 bytes (exactly 2 cache lines)

impl MetaAligned128 {
    pub fn new(lamports: u64, executable: bool, owner: [u8; 32], pubkey: [u8; 32]) -> Self {
        Self {
            lamports,
            executable,
            padding1: [0u8; 55],
            owner,
            pubkey,
        }
    }

    /// Hash this metadata
    pub fn hash(&self) -> blake3::Hash {
        let mut hasher = blake3::Hasher::new();
        
        hasher.update(&self.lamports.to_le_bytes());
        hasher.update(&[self.executable as u8]);
        hasher.update(&self.owner);
        hasher.update(&self.pubkey);
        
        hasher.finalize()
    }
}

/// Reordered 64-byte layout: small fields first for better packing
#[repr(C, align(64))]
#[derive(Debug, Clone)]
pub struct MetaReordered64 {
    pub lamports: u64,        // 8 bytes
    pub executable: bool,     // 1 byte
    pub padding: [u8; 23],    // 23 bytes padding
    pub owner: [u8; 32],      // 32 bytes
}  // Total: 64 bytes

impl MetaReordered64 {
    pub fn new(lamports: u64, executable: bool, owner: [u8; 32], _pubkey: [u8; 32]) -> Self {
        Self {
            lamports,
            executable,
            padding: [0u8; 23],
            owner,
        }
    }

    /// Hash with pubkey passed separately
    pub fn hash(&self, pubkey: &[u8; 32]) -> blake3::Hash {
        let mut hasher = blake3::Hasher::new();
        
        hasher.update(&self.lamports.to_le_bytes());
        hasher.update(&[self.executable as u8]);
        hasher.update(&self.owner);
        hasher.update(pubkey);
        
        hasher.finalize()
    }
}



/// Struct-of-Arrays (SoA) layout for batch processing
/// This is Andrew Kelley's Technique #3: Eliminate padding with SoA
///
/// Benefits:
/// - Zero padding waste between fields
/// - Better cache locality when accessing same field across many accounts
/// - SIMD-friendly (can process multiple lamports at once)
/// - Sequential memory access for each field
#[derive(Debug, Clone)]
pub struct MetadataSoA {
    pub lamports: Vec<u64>,
    pub executable: Vec<bool>,
    pub owners: Vec<[u8; 32]>,
    pub pubkeys: Vec<[u8; 32]>,
}

impl MetadataSoA {
    /// Create empty SoA with given capacity
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            lamports: Vec::with_capacity(capacity),
            executable: Vec::with_capacity(capacity),
            owners: Vec::with_capacity(capacity),
            pubkeys: Vec::with_capacity(capacity),
        }
    }

    /// Create SoA from a single account's data
    pub fn from_single(lamports: u64, executable: bool, owner: [u8; 32], pubkey: [u8; 32]) -> Self {
        Self {
            lamports: vec![lamports],
            executable: vec![executable],
            owners: vec![owner],
            pubkeys: vec![pubkey],
        }
    }

    /// Add an account to the SoA
    pub fn push(&mut self, lamports: u64, executable: bool, owner: [u8; 32], pubkey: [u8; 32]) {
        self.lamports.push(lamports);
        self.executable.push(executable);
        self.owners.push(owner);
        self.pubkeys.push(pubkey);
    }

    /// Number of accounts stored
    pub fn len(&self) -> usize {
        self.lamports.len()
    }

    /// Check if empty
    pub fn is_empty(&self) -> bool {
        self.lamports.is_empty()
    }

    /// Hash all accounts in the SoA
    /// This is where SoA shines: sequential access through each field array
    pub fn hash_all(&self) -> Vec<blake3::Hash> {
        (0..self.len())
            .map(|i| self.hash_at(i))
            .collect()
    }

    /// Hash a single account at index i
    pub fn hash_at(&self, i: usize) -> blake3::Hash {
        let mut hasher = blake3::Hasher::new();
        
        hasher.update(&self.lamports[i].to_le_bytes());
        hasher.update(&[self.executable[i] as u8]);
        hasher.update(&self.owners[i]);
        hasher.update(&self.pubkeys[i]);
        
        hasher.finalize()
    }

    /// Create test data for benchmarking
    pub fn new_with_test_data(count: usize) -> Self {
        let mut soa = Self::with_capacity(count);
        for i in 0..count {
            soa.push(
                123_456_789 + i as u64,
                i % 2 == 0,
                [i as u8; 32],
                [(i + 1) as u8; 32],
            );
        }
        soa
    }
}