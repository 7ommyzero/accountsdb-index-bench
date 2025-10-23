//! becnhmaro for Array-of-Structs AoS vs Struct-of-Arrays SoA (Andrew Kelley)
//! run cargo bench --bench cache_alignment
//! just 3 tests to show when each approach wins:
//! 
//! TLDR::::
//! 
//! 1. Batch hashing - barely any difference (both have to access all fields anyways in their entirety)
//! 
//! 2. Field access - SoA wins 3-4x. because sequential memory access, cheaper to traverse one vec (SoA)
//!                   to find the account data you need rather than search ALL accounts 
//!                   to find specific data from one account (AoS). In this test we add up the lamports of all 10,000 accounts.
//!                   This lets us ignore all the other data fields.
//! 
//! 3. Creation - AoS wins ~1.5-2x creating an account is 1 entry push versus 
//!               SoA having to do four seperate operations  Vec<>(lamports, executable bool, owner, pubkey) for each account

use accountsdb_index_bench::metadata_layouts::{MetaOriginal73, MetadataSoA};
use criterion::{criterion_group, criterion_main, Criterion};
use std::hint::black_box;

const COUNT: usize = 10_000;

fn test_data() -> (u64, bool, [u8; 32], [u8; 32]) {
    (123_456_789, false, [0xAB; 32], [0xCD; 32])
}

/// Test 1: Batch Hashing (tldr AoS vs SoA are equal)
fn bench_batch_hash(c: &mut Criterion) {
    let (lamports, executable, owner, pubkey) = test_data();
    
    let aos: Vec<_> = (0..COUNT)
        .map(|_| MetaOriginal73::new(lamports, executable, owner, pubkey))
        .collect();
    
    let soa = MetadataSoA::new_with_test_data(COUNT);
    
    let mut group = c.benchmark_group("batch_hash_10k_accounts");
    
    group.bench_function("aos", |b| {
        b.iter(|| {
            let hashes: Vec<_> = aos.iter().map(|m| m.hash()).collect();
            black_box(hashes);
        });
    });
    
    group.bench_function("soa", |b| {
        b.iter(|| black_box(soa.hash_all()));
    });
    
    group.finish();
}

/// Test 2: Field Access (tldr SoA wins by 3 or 4x)
fn bench_field_access(c: &mut Criterion) {
    let soa = MetadataSoA::new_with_test_data(COUNT);
    let aos: Vec<_> = (0..COUNT)
        .map(|i| MetaOriginal73::new(
            soa.lamports[i],
            soa.executable[i],
            soa.owners[i],
            soa.pubkeys[i],
        ))
        .collect();
    
    let mut group = c.benchmark_group("sum_lamports_10k_accounts");
    
    group.bench_function("aos", |b| {
        b.iter(|| {
            let sum: u64 = aos.iter().map(|m| m.lamports).sum();
            black_box(sum);
        });
    });
    
    group.bench_function("soa", |b| {
        b.iter(|| {
            let sum: u64 = soa.lamports.iter().sum();
            black_box(sum);
        });
    });
    
    group.finish();
}

/// Test 3: Creation (tldr AoS wins roughly 2x)
fn bench_creation(c: &mut Criterion) {
    let (lamports, executable, owner, pubkey) = test_data();
    
    let mut group = c.benchmark_group("create_10k_accounts");
    
    group.bench_function("aos", |b| {
        b.iter(|| {
            let mut aos = Vec::with_capacity(COUNT);
            for _ in 0..COUNT {
                aos.push(MetaOriginal73::new(lamports, executable, owner, pubkey));
            }
            black_box(aos);
        });
    });
    
    group.bench_function("soa", |b| {
        b.iter(|| {
            let mut soa = MetadataSoA::with_capacity(COUNT);
            for _ in 0..COUNT {
                soa.push(lamports, executable, owner, pubkey);
            }
            black_box(soa);
        });
    });
    
    group.finish();
}

criterion_group!(benches, bench_batch_hash, bench_field_access, bench_creation);
criterion_main!(benches);



/*

ONLY TO FIND OUT LATER ::::::::

LINE 290 - 299 in accounts_index.rs

#[derive(Debug)]
/// T: account info type to interact in in-memory items
/// U: account info type to be persisted to disk
pub struct AccountsIndex<T: IndexValue, U: DiskIndexValue + From<T> + Into<T>> {
    pub account_maps: Box<[Arc<InMemAccountsIndex<T, U>>]>,
    pub bin_calculator: PubkeyBinCalculator24,
    program_id_index: SecondaryIndex<RwLockSecondaryIndexEntry>,
    spl_token_mint_index: SecondaryIndex<RwLockSecondaryIndexEntry>,
    spl_token_owner_index: SecondaryIndex<RwLockSecondaryIndexEntry>,
    pub roots_tracker: RwLock<RootsTracker>,
    ongoing_scan_roots: RwLock<BTreeMap<Slot, u64>>,

this basically is doing AoS tricks with frequently accessed account data 
like program_id, spl_token_mint, spl_token_owner

*/