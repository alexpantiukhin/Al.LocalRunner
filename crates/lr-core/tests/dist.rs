use lr_core::Dist;

fn of(values: impl IntoIterator<Item = u64>) -> Dist {
    let mut d = Dist::default();
    for v in values {
        d.record(v);
    }
    d
}

#[test]
fn values_up_to_five_are_exact() {
    let s = of(1..=5).summary().unwrap();
    assert_eq!(s.count, 5);
    assert_eq!(s.min, 1);
    assert_eq!(s.max, 5);
    assert_eq!(s.avg, 3);
    assert_eq!(s.median, 3);
    assert_eq!(s.p95, 5);
}

#[test]
fn p95_stays_within_a_fifth_above_the_true_value() {
    let s = of((1..=1000u64).map(|i| i * 1000)).summary().unwrap();
    assert!(s.p95 >= 950_000, "{}", s.p95);
    assert!(s.p95 <= 1_140_000, "{}", s.p95);
}

#[test]
fn merging_equals_recording_everything_in_one() {
    let mut a = of(1..=250);
    let b = of(251..=500);
    a.merge(&b);
    assert_eq!(a, of(1..=500));
}

#[test]
fn an_empty_dist_has_no_summary() {
    let d = Dist::default();
    assert!(d.is_empty());
    assert!(d.summary().is_none());
}

#[test]
fn merging_an_empty_dist_changes_nothing() {
    let mut a = of(1..=10);
    let before = a.clone();
    a.merge(&Dist::default());
    assert_eq!(a, before);
    let mut e = Dist::default();
    e.merge(&before);
    assert_eq!(e, before);
}

#[test]
fn u64_max_does_not_overflow() {
    let s = of([u64::MAX, u64::MAX]).summary().unwrap();
    assert_eq!(s.max, u64::MAX);
    assert_eq!(s.min, u64::MAX);
    assert_eq!(s.p95, u64::MAX);
}

#[test]
fn a_dist_survives_json() {
    let d = of([3, 70, 4_000, 90_000]);
    let back: Dist = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
    assert_eq!(back, d);
    let empty = serde_json::to_string(&Dist::default()).unwrap();
    assert!(!empty.contains("buckets"), "{empty}");
}

#[test]
fn a_bucket_index_of_a_peer_beyond_the_scheme_is_clamped_and_does_not_panic() {
    let wild: Dist =
        serde_json::from_str(r#"{"count":2,"sum":10,"min":4,"max":6,"buckets":[[200,1],[65535,1]]}"#)
            .unwrap();
    let alone = wild.summary().unwrap();
    assert_eq!(alone.p95, 6);
    let mut merged = of([5]);
    merged.merge(&wild);
    let s = merged.summary().unwrap();
    assert_eq!(s.count, 3);
    assert_eq!(s.max, 6);
}
