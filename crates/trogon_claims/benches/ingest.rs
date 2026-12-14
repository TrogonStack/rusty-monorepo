#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use trogon_claims::{
    AuthenticationType, Claim, ClaimText, ClaimValue, DynamicClaims, Identity, IdentityBuilder, IngestProfile, Issuer,
    NameClaimType, RawClaims, RoleClaimType, WellKnownClaim,
};

struct CountingAllocator;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        System.dealloc(pointer, layout);
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        System.realloc(pointer, layout, new_size)
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

const PAYLOAD: &str = r#"{
  "iss": "https://issuer.example.com",
  "sub": "user-4f9c1e",
  "aud": ["https://api.example.com", "https://admin.example.com"],
  "exp": 1443904177,
  "nbf": 1443904077,
  "iat": 1443904077,
  "jti": "5b1e2f2a-9d8c-4d0f-8f6a-0d6b6f6f7d11",
  "scope": "read write",
  "client_id": "web-frontend",
  "email": "user@example.com",
  "email_verified": true,
  "name": "Ada Lovelace"
}"#;

const ITERATIONS: usize = 20_000;

fn measure(label: &str, mut work: impl FnMut()) -> usize {
    for _ in 0..1_000 {
        work();
    }
    let allocations_before = ALLOCATIONS.load(Ordering::Relaxed);
    let started = Instant::now();
    for _ in 0..ITERATIONS {
        work();
    }
    let elapsed = started.elapsed();
    let allocations = ALLOCATIONS.load(Ordering::Relaxed) - allocations_before;
    println!(
        "{label:<28} {:>8} ns/iter {:>6} allocs/iter",
        elapsed.as_nanos() / ITERATIONS as u128,
        allocations / ITERATIONS,
    );
    allocations
}

fn prebuilt() -> IdentityBuilder {
    IdentityBuilder::new(
        AuthenticationType::try_new("jwt").unwrap(),
        NameClaimType::new(WellKnownClaim::Sub.into()),
        RoleClaimType::new(WellKnownClaim::Roles.into()),
    )
}

fn measure_prebuilt() {
    const COUNT: usize = 12;
    const BATCH: usize = 100;
    let issuer = Issuer::try_new("https://issuer.example.com").unwrap();
    let claims: Vec<_> = (0..COUNT)
        .map(|index| {
            let (kind, text) = match index {
                0 => (WellKnownClaim::Iss, issuer.as_str()),
                1 => (WellKnownClaim::Sub, "user-42"),
                _ => (WellKnownClaim::Roles, "member"),
            };
            Claim::builder(kind.into(), ClaimValue::Text(ClaimText::from(text.to_owned())))
                .issuer(issuer.clone())
                .build()
        })
        .collect();
    let mut allocations = 0;
    let mut elapsed = std::time::Duration::ZERO;
    for _ in 0..ITERATIONS / BATCH {
        let inputs = vec![claims.clone(); BATCH];
        let before = ALLOCATIONS.load(Ordering::Relaxed);
        let start = Instant::now();
        for input in inputs {
            black_box(prebuilt().with_claims(black_box(input)).try_build().unwrap());
        }
        elapsed += start.elapsed();
        allocations += ALLOCATIONS.load(Ordering::Relaxed) - before;
    }
    println!(
        "12 prebuilt claims: {} ns/iter, {} allocs/iter",
        elapsed.as_nanos() / ITERATIONS as u128,
        allocations / ITERATIONS,
    );
    assert_eq!(allocations, ITERATIONS, "one identity allocation per prebuilt batch");
}

fn main() {
    let profile = IngestProfile::new(
        AuthenticationType::try_new("jwt").unwrap(),
        NameClaimType::new(WellKnownClaim::Name.into()),
        RoleClaimType::new(WellKnownClaim::Roles.into()),
    );
    let raw = RawClaims::from_slice(PAYLOAD.as_bytes()).unwrap();
    println!("payload members: {}", raw.len());

    measure("RawClaims::from_slice", || {
        black_box(RawClaims::from_slice(black_box(PAYLOAD.as_bytes())).unwrap());
    });

    measure("Identity::ingest (raw ready)", || {
        black_box(Identity::<DynamicClaims>::ingest(black_box(&raw), &profile).unwrap());
    });

    measure("from_slice + ingest", || {
        let raw = RawClaims::from_slice(black_box(PAYLOAD.as_bytes())).unwrap();
        black_box(Identity::<DynamicClaims>::ingest(&raw, &profile).unwrap());
    });

    let mut counts = Vec::new();
    for count in [2, 12, 48] {
        let mut payload = String::from(r#"{"iss":"example","sub":"sample""#);
        for index in 2..count {
            payload.push_str(&format!(r#","custom_{index}":"text""#));
        }
        payload.push('}');
        let raw = RawClaims::from_slice(payload.as_bytes()).unwrap();
        assert_eq!(raw.len(), count);
        counts.push(measure(&format!("ingest {count} scalar claims"), || {
            black_box(Identity::<DynamicClaims>::ingest(black_box(&raw), &profile).unwrap());
        }));
    }
    measure_prebuilt();
    assert!(
        counts.windows(2).all(|pair| pair[0] == pair[1]),
        "flat scalar ingestion grew with claim count: {counts:?}"
    );
}
