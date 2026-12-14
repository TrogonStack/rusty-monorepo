#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use trogon_claims::ingest::IngestClaims;
use trogon_claims::{
    AuthenticationType, Claim, ClaimSet, ClaimText, ClaimValue, DynamicClaims, Identity, IdentityBuilder, IngestError,
    IngestProfile, Issuer, NameClaimType, PrincipalKey, RawClaims, RoleClaimType, WellKnownClaim,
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

struct TypedClaims {
    key: PrincipalKey,
    counters: [i64; 10],
}

impl ClaimSet for TypedClaims {}

impl IngestClaims for TypedClaims {
    fn try_from_raw(raw: &RawClaims, key: &PrincipalKey) -> Result<Self, IngestError> {
        let mut counters = [0; 10];
        for (index, (_, value)) in raw.iter().skip(2).enumerate() {
            counters[index] = value.number_text().unwrap().parse().unwrap();
        }
        Ok(Self {
            key: key.clone(),
            counters,
        })
    }
}

fn measure_typed(profile: &IngestProfile) {
    let raw = RawClaims::from_slice(
        br#"{"iss":"example","sub":"sample","a":0,"b":1,"c":2,"d":3,"e":4,"f":5,"g":6,"h":7,"i":8,"j":9}"#,
    )
    .unwrap();
    assert_eq!(raw.len(), 12);
    let parsed = Identity::<TypedClaims>::ingest(&raw, profile).unwrap();
    assert_eq!(parsed.identity().claims().key.sub().as_str(), "sample");
    assert_eq!(parsed.identity().claims().counters, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    let allocations = measure("12 typed claims (raw ready)", || {
        black_box(Identity::<TypedClaims>::ingest(black_box(&raw), profile).unwrap());
    });
    assert_eq!(allocations, ITERATIONS, "one allocation per typed identity");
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

    let mixed = measure("Identity::ingest (raw ready)", || {
        black_box(Identity::<DynamicClaims>::ingest(black_box(&raw), &profile).unwrap());
    });

    measure("from_slice + ingest", || {
        let raw = RawClaims::from_slice(black_box(PAYLOAD.as_bytes())).unwrap();
        black_box(Identity::<DynamicClaims>::ingest(&raw, &profile).unwrap());
    });

    measure_prebuilt();
    measure_typed(&profile);
    for (shape, value) in [
        ("scalar", r#""text""#),
        ("escaped", r#""a\u0020b""#),
        ("array", r#"["left","right"]"#),
    ] {
        let mut counts = Vec::new();
        for count in [2, 12, 48] {
            let mut payload = String::from(r#"{"iss":"example","sub":"sample""#);
            for index in 2..count {
                payload.push_str(&format!(r#","custom_{index}":{value}"#));
            }
            payload.push('}');
            let raw = RawClaims::from_slice(payload.as_bytes()).unwrap();
            assert_eq!(raw.len(), count);
            counts.push(measure(&format!("ingest {count} {shape} claims"), || {
                black_box(Identity::<DynamicClaims>::ingest(black_box(&raw), &profile).unwrap());
            }));
        }
        assert_eq!(mixed, counts[0], "mixed JWT projection must match the scalar baseline");
        assert!(
            counts.windows(2).all(|pair| pair[0] == pair[1]),
            "{shape} ingestion grew with claim count: {counts:?}"
        );
    }
}
