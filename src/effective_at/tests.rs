use super::*;
use crate::data::release_data::{ReleaseData, ReleaseDataRelease};
use crate::immutable_loader::ImmutableLoader;
use chrono::TimeZone;
use std::collections::HashMap;
use std::sync::OnceLock;

fn at(hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, hour, 0, 0).unwrap()
}

/// A project as a provider builds it, carrying the release metadata an artifact declares.
fn project(effective_at: Option<DateTime<Utc>>, content_hash: Option<Vec<u8>>) -> Arc<Project> {
    let release_data = ReleaseData {
        release: Some(ReleaseDataRelease {
            effective_at,
            ..Default::default()
        }),
        ..Default::default()
    };
    Arc::new(Project {
        engine: ImmutableLoader::new(HashMap::new(), HashMap::new(), Some(release_data))
            .into_engine(),
        content_hash,
        rules_spec: OnceLock::new(),
    })
}

#[test]
fn a_release_with_no_date_is_in_force_as_soon_as_it_is_loaded() {
    assert_eq!(not_yet_in_force(&project(None, None), at(9)), None);
}

#[test]
fn a_release_dated_in_the_past_is_already_in_force() {
    let yesterday = at(9) - chrono::Duration::days(1);
    assert_eq!(
        not_yet_in_force(&project(Some(yesterday), None), at(9)),
        None
    );
}

/// The boundary a bank sets: a policy effective at 00:00 decides the first case of the day.
#[test]
fn a_release_is_in_force_at_its_own_instant_not_after_it() {
    let noon = at(12);
    assert_eq!(not_yet_in_force(&project(Some(noon), None), noon), None);
    assert_eq!(
        not_yet_in_force(
            &project(Some(noon), None),
            noon - chrono::Duration::seconds(1)
        ),
        Some(noon)
    );
}

#[test]
fn a_waiting_release_goes_live_only_once_its_instant_has_passed() {
    let pending = Pending::default();
    pending.hold("credit-pme", project(Some(at(12)), None), at(12));
    assert!(pending.holds("credit-pme"));

    assert!(pending.due(at(11)).is_empty(), "not yet");
    assert_eq!(pending.len(), 1, "it is still waiting");

    let due = pending.due(at(12));
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].0, "credit-pme");
    assert!(pending.is_empty(), "it is applied once, not every tick");
}

#[test]
fn the_last_schedule_published_is_the_one_that_counts() {
    let pending = Pending::default();
    pending.hold("credit-pme", project(Some(at(12)), Some(vec![1])), at(12));
    pending.hold("credit-pme", project(Some(at(18)), Some(vec![2])), at(18));
    assert_eq!(pending.len(), 1);
    assert!(
        pending.due(at(12)).is_empty(),
        "the replaced schedule does not apply at the old instant"
    );
    assert_eq!(pending.due(at(18)).len(), 1);
}

/// Cancelling a schedule republishes the live release, so what was waiting is dropped.
#[test]
fn a_cancelled_schedule_never_applies() {
    let pending = Pending::default();
    pending.hold("credit-pme", project(Some(at(12)), None), at(12));
    pending.forget("credit-pme");
    assert!(pending.is_empty());
    assert!(pending.due(at(23)).is_empty());
}

#[test]
fn re_reading_the_same_waiting_artifact_is_not_a_change() {
    let pending = Pending::default();
    pending.hold(
        "credit-pme",
        project(Some(at(12)), Some(vec![7, 7])),
        at(12),
    );
    assert!(pending.holds_artifact("credit-pme", Some(&[7, 7])));
    // A different artifact at the same key is a new schedule, and must be read as one.
    assert!(!pending.holds_artifact("credit-pme", Some(&[9])));
    assert!(!pending.holds_artifact("credit-pme", None));
    assert!(!pending.holds_artifact("another", Some(&[7, 7])));
}

#[test]
fn the_waiting_projects_are_named_so_a_removed_artifact_is_noticed() {
    let pending = Pending::default();
    pending.hold("credit-pme", project(Some(at(12)), None), at(12));
    pending.hold("retail", project(Some(at(13)), None), at(13));
    let mut keys = pending.keys();
    keys.sort();
    assert_eq!(keys, ["credit-pme", "retail"]);
}
