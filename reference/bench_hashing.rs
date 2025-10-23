use {
    criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput},
    solana_account::AccountSharedData,
    solana_accounts_db::accounts_db::AccountsDb,
    solana_pubkey::Pubkey,
};

#[cfg(not(any(target_env = "msvc", target_os = "freebsd")))]
#[global_allocator]
static GLOBAL: jemallocator::Jemalloc = jemallocator::Jemalloc;
/*

jemallocator is a high-performance memory allocator designed to replace the default system allocator.


System allocators vary wildly across platforms (Linux glibc vs macOS vs Windows). 
Using jemalloc ensures consistent benchmark results regardless of OS.

Some features of Jemallocator:
Size-classes: Groups similarly sized allocations together
Thread-local arenas: Separate data per thread (no sharing = better cache) -- sidenote::: arenas are pre-allocated memory chunks
                                                                                         that give out pieces of memory by incrementing
                                                                                         pointers. no malloc/free, just clear the whole
                                                                                         arena when its full.

*/

const KB: usize = 1024;
const MB: usize = KB * KB;

const DATA_SIZES: [usize; 6] = [
    0,       // the smallest account -- cache friendly fits in L1
    165,     // the size of an spl token account -- cache-friendly, probably L1/L2
    200,     // the size of a stake account -- L1 or L2 also
    KB,      // a medium sized account -- L2 or L3 probably
    MB,      // a large sized account -- main RAM, not cached
    10 * MB, // the largest account -- main RAM? or disk?
];

/// The number of bytes of *non account data* that are also hashed as
/// part of computing an account's hash.
///
/// Ensure this constant stays in sync with the value of `META_SIZE` in
/// AccountsDb::hash_account_helper().
const META_SIZE: usize = 73; //self-note, if meta_size is 73 bytes then it is straddling 2 cache lines, {64bytes}|{9 bytes}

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


//::::::::::::::::::::::::::::::::::::::::
// :::FROM ACCOUNTSDB.RS LINE 4829 - 4862
//::::::::::::::::::::::::::::::::::::::::

/*/// Hashes `account` and returns the underlying Hasher

    fn hash_account_helper(account: &impl ReadableAccount, pubkey: &Pubkey) -> blake3::Hasher {
        let mut hasher = blake3::Hasher::new();

        // allocate a buffer on the stack that's big enough
        // to hold a token account or a stake account


        const META_SIZE: usize = 8 /* lamports */ + 1 /* executable */ + 32 /* owner */ + 32 /* pubkey */;



        const DATA_SIZE: usize = 200; // stake accounts are 200 B and token accounts are 165-182ish B
        const BUFFER_SIZE: usize = META_SIZE + DATA_SIZE;
        let mut buffer = SmallVec::<[u8; BUFFER_SIZE]>::new();

        // collect lamports into buffer to hash
        buffer.extend_from_slice(&account.lamports().to_le_bytes());

        let data = account.data();
        if data.len() > DATA_SIZE {
            // For larger accounts whose data can't fit into the buffer, update the hash now.
            hasher.update(&buffer);
            buffer.clear();

            // hash account's data
            hasher.update(data);
        } else {
            // For small accounts whose data can fit into the buffer, append it to the buffer.
            buffer.extend_from_slice(data);
        }

        // collect executable, owner, and pubkey into buffer to hash
        buffer.push(account.executable().into());
        buffer.extend_from_slice(account.owner().as_ref());
        buffer.extend_from_slice(pubkey.as_ref());
        hasher.update(&buffer);

        hasher
    } */

fn bench_hash_account(c: &mut Criterion) {
    let lamports = 123_456_789;
    let owner = Pubkey::default();
    let address = Pubkey::default();

    let mut group = c.benchmark_group("hash_account");
    for data_size in DATA_SIZES {
        let num_bytes = META_SIZE.checked_add(data_size).unwrap();
        group.throughput(Throughput::Bytes(num_bytes as u64));
        let account = AccountSharedData::new(lamports, data_size, &owner);
        group.bench_function(BenchmarkId::new("lattice", data_size), |b| {
            b.iter(|| AccountsDb::lt_hash_account(&account, &address));
        });
    }
}

criterion_group!(benches, bench_hash_account);
criterion_main!(benches);
