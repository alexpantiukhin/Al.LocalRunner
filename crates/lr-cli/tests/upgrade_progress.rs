use lr_cli::commands::service_cmd::jobs_line;
use lr_cli::commands::upgrade_fetch::{compose_note, Progress};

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

#[test]
fn compose_files_are_named_as_edited_in_place_and_without_them_nothing_is_said() {
    assert_eq!(compose_note(&[]), "");
    let note = compose_note(&["a/compose.yml".into(), "b.yml".into()]);
    assert!(
        note.contains("a/compose.yml, b.yml") && note.contains("in place"),
        "{note}"
    );
    assert!(note.contains("downloaded and verified first"), "{note}");
}

#[test]
fn the_update_service_line_names_the_running_jobs() {
    assert_eq!(jobs_line(0), "no job runs now");
    assert!(jobs_line(1).starts_with("1 job runs now"));
    assert!(jobs_line(3).starts_with("3 jobs run now"));
}
