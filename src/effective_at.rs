//! Releases that take effect on a date (DNK-78).
//!
//! A bank publishes a credit policy effective from a set instant. Studio publishes that
//! release's artifact as soon as it is approved, carrying `release.effectiveAt`; the agent
//! loads it but keeps serving what it already holds until the instant passes. The switch then
//! needs nothing from Studio, so an outage there cannot delay a policy taking effect.
//!
//! The switch lands on a refresh tick, so a release is live within one poll interval of its
//! instant. A cold agent that holds only a release not yet in force serves nothing for that
//! project: a policy the bank said is not yet in force must never decide a real case, and an
//! instance that applied it early would be exactly the failure this exists to prevent.

use chrono::{DateTime, Utc};
use dashmap::DashMap;
use std::sync::Arc;

use crate::provider::Project;

/// A release loaded but not yet in force, with the instant it takes effect.
#[derive(Debug)]
pub struct Scheduled {
    pub project: Arc<Project>,
    pub effective_at: DateTime<Utc>,
}

/// The releases waiting for their instant, by project key. Empty on an installation that
/// schedules nothing, which is every installation until someone sets a date.
#[derive(Debug, Default)]
pub struct Pending(DashMap<String, Scheduled>);

impl Pending {
    /// Holds a release until `effective_at`, replacing any release already waiting for this
    /// project: the last schedule published is the one that counts.
    pub fn hold(&self, key: &str, project: Arc<Project>, effective_at: DateTime<Utc>) {
        self.0.insert(
            key.to_string(),
            Scheduled {
                project,
                effective_at,
            },
        );
    }

    /// Forgets what this project was holding. Cancelling a schedule republishes the release
    /// that is live, so the agent must drop what it was waiting for rather than apply it
    /// later.
    pub fn forget(&self, key: &str) {
        self.0.remove(key);
    }

    pub fn holds(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    /// Whether this project is already waiting with exactly this artifact. A release held for
    /// its instant is loaded, so re-reading the same bytes is not a change: without this the
    /// agent would re-hold and re-log it on every poll until the instant arrived.
    pub fn holds_artifact(&self, key: &str, content_hash: Option<&[u8]>) -> bool {
        self.0
            .get(key)
            .is_some_and(|held| held.project.content_hash.as_deref() == content_hash)
    }

    /// The projects waiting, by key.
    pub fn keys(&self) -> Vec<String> {
        self.0.iter().map(|entry| entry.key().to_string()).collect()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The releases whose instant has passed, removed from the wait. Compared against the
    /// agent's own clock in UTC, so a time zone is the writer's concern, never the reader's.
    pub fn due(&self, now: DateTime<Utc>) -> Vec<(String, Arc<Project>)> {
        let due: Vec<String> = self
            .0
            .iter()
            .filter(|entry| entry.effective_at <= now)
            .map(|entry| entry.key().to_string())
            .collect();
        due.into_iter()
            .filter_map(|key| {
                self.0
                    .remove(&key)
                    .map(|(key, scheduled)| (key, scheduled.project))
            })
            .collect()
    }
}

/// When a loaded release takes effect, if it is not in force yet. `None` means serve it now:
/// it carries no date, its date has passed, or the artifact predates the field entirely.
pub fn not_yet_in_force(project: &Project, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    use crate::engine_ext::EngineExtension;

    let effective_at = project.engine.release_data()?.effective_at()?;
    (effective_at > now).then_some(effective_at)
}

#[cfg(test)]
#[path = "effective_at/tests.rs"]
mod tests;
