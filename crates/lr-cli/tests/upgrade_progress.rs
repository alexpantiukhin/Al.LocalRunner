use lr_cli::commands::upgrade_fetch::Progress;

const MB: u64 = 1024 * 1024;

#[test]
fn a_small_first_chunk_prints_nothing() {
    let mut p = Progress::default();
    assert_eq!(p.observe("a.zip", 64 * 1024, Some(40 * MB)), None);
}

#[test]
fn a_line_is_printed_for_every_eight_megabytes() {
    let mut p = Progress::default();
    assert_eq!(p.observe("a.zip", 7 * MB, Some(40 * MB)), None);
    assert_eq!(
        p.observe("a.zip", 8 * MB, Some(40 * MB)).as_deref(),
        Some("  a.zip: 8 of 40 MB")
    );
    assert_eq!(p.observe("a.zip", 12 * MB, Some(40 * MB)), None);
    assert_eq!(
        p.observe("a.zip", 16 * MB, Some(40 * MB)).as_deref(),
        Some("  a.zip: 16 of 40 MB")
    );
}

#[test]
fn the_end_of_the_file_is_always_reported() {
    let mut p = Progress::default();
    assert_eq!(
        p.observe("a.zip", 3 * MB, Some(3 * MB)).as_deref(),
        Some("  a.zip: 3 of 3 MB")
    );
}

#[test]
fn an_unknown_total_prints_only_the_size_so_far() {
    let mut p = Progress::default();
    assert_eq!(
        p.observe("a.zip", 9 * MB, None).as_deref(),
        Some("  a.zip: 9 MB")
    );
}

#[test]
fn a_second_file_starts_counting_again() {
    let mut p = Progress::default();
    p.observe("a.zip", 20 * MB, Some(20 * MB));
    assert_eq!(p.observe("b.zip", MB, Some(30 * MB)), None);
}
