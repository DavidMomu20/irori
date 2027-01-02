//! The user's own play statuses in a sync: what each one is, and which games
//! are in them.
//!
//! Both are registers apart from the play statuses, like a game's own links
//! are apart from its title: an Irori that doesn't know them leaves them out
//! of what it publishes, instead of publishing play statuses without them as
//! if the user had taken the games out.

use std::collections::{BTreeMap, BTreeSet};

use irori_services::play_status::{CustomStatus, PlayStatus, PlayStatusRecord};
use irori_services::userdata::UserData;
use serde::{Deserialize, Serialize};

use super::{
    Conflict, ConflictField, Dating, Reg, Registers, Seen, Shared, View, note, take, values,
};

/// A game's place in one of the user's own statuses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SharedStatusPick {
    /// Id of the [`CustomStatus`].
    pub custom: String,
    /// When the game's status was set, as its play status says.
    pub since: String,
    /// The play status it was picked on top of; `None` when it counts as none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<PlayStatus>,
}

type Picks = BTreeMap<String, Option<SharedStatusPick>>;
type PlayStatuses = BTreeMap<String, Option<PlayStatusRecord>>;

/// The statuses the user made, by id.
pub(super) fn definitions(d: &UserData) -> BTreeMap<String, Option<CustomStatus>> {
    d.custom_statuses
        .iter()
        .map(|(id, status)| (id.clone(), Some(status.clone())))
        .collect()
}

/// Play statuses as every version knows them.
pub(super) fn built_in(d: &UserData) -> PlayStatuses {
    d.play_status
        .iter()
        .map(|(key, record)| (key.clone(), Some(without_custom(record))))
        .collect()
}

fn without_custom(record: &PlayStatusRecord) -> PlayStatusRecord {
    PlayStatusRecord {
        custom: None,
        ..record.clone()
    }
}

/// The games in a status the user made.
pub(super) fn picks(d: &UserData) -> Picks {
    let counted = d.play_status.iter().filter_map(|(key, record)| {
        let pick = SharedStatusPick {
            custom: record.custom.clone()?,
            since: record.since.clone(),
            base: Some(record.status),
        };
        Some((key.clone(), Some(pick)))
    });
    let uncounted = d
        .uncounted_status
        .iter()
        .filter(|(key, _)| !d.play_status.contains_key(*key))
        .map(|(key, record)| {
            let pick = SharedStatusPick {
                custom: record.custom.clone(),
                since: record.since.clone(),
                base: None,
            };
            (key.clone(), Some(pick))
        });
    counted.chain(uncounted).collect()
}

/// The merged play statuses, and the picks that still go with them: an older
/// Irori changes the first without the second, so a pick made on top of
/// another play status no longer holds.
pub(super) fn settled(regs: &Registers) -> (PlayStatuses, Picks) {
    let mut statuses = values(&regs.play_status);
    for record in statuses.values_mut().flatten() {
        record.custom = None;
    }
    let mut picks = values(&regs.custom_status_games);
    picks.retain(|key, pick| {
        let Some(pick) = pick else { return false };
        match (pick.base, statuses.get(key).and_then(Option::as_ref)) {
            (Some(base), Some(status)) => status.status == base && status.since == pick.since,
            (None, None) => true,
            _ => false,
        }
    });
    (statuses, picks)
}

/// A game with a play status and in a status that counts as none keeps the
/// one set last. The other is cleared as part of that same change, not as a
/// new one, which would win over changes that haven't arrived yet.
fn keep_last(regs: &mut Registers) {
    for (key, pick) in &mut regs.custom_status_games {
        let uncounted = pick.value.as_ref().is_some_and(|p| p.base.is_none());
        let Some(status) = regs.play_status.get_mut(key) else {
            continue;
        };
        if !uncounted || status.value.is_none() {
            continue;
        }
        if pick.after(status) {
            *status = cleared_by(pick);
        } else {
            *pick = cleared_by(status);
        }
    }
}

fn cleared_by<T, U>(winner: &Reg<U>) -> Reg<Option<T>> {
    Reg {
        value: None,
        at: winner.at,
        // No device's: what the winner itself set at that time goes first.
        by: String::new(),
        over: winner.over,
    }
}

/// Record the picks that changed here. One left behind by a play status set
/// on an older Irori isn't a change: what it belongs to may still arrive.
pub(super) fn note_picks(
    regs: &mut Registers,
    held: &Picks,
    view: &View,
    me: &str,
    dating: Dating,
) -> usize {
    let mut current = view.custom_status_games.clone();
    for (key, pick) in &regs.custom_status_games {
        if pick.value.is_some() && !held.contains_key(key) {
            current
                .entry(key.clone())
                .or_insert_with(|| pick.value.clone());
        }
    }
    note(&mut regs.custom_status_games, &current, me, |v| {
        dating.at(v.as_ref().map(|p| p.since.as_str()))
    })
}

/// Put merged values into `d`.
pub(super) fn apply(
    d: &mut UserData,
    definitions: BTreeMap<String, Option<CustomStatus>>,
    statuses: PlayStatuses,
    picks: Picks,
) {
    d.custom_statuses = definitions
        .into_iter()
        .filter_map(|(id, status)| Some((id, status?)))
        .collect();
    d.play_status = statuses
        .into_iter()
        .filter_map(|(key, record)| Some((key, record?)))
        .collect();
    d.uncounted_status.clear();
    for (key, pick) in picks {
        let Some(pick) = pick else { continue };
        if pick.base.is_none() {
            let record = irori_services::play_status::UncountedStatusRecord {
                custom: pick.custom,
                since: pick.since,
            };
            d.uncounted_status.insert(key, record);
        } else if let Some(record) = d.play_status.get_mut(&key) {
            record.custom = Some(pick.custom);
        }
    }
}

/// Keep the newest of every register. Two edits of a status at about the
/// same time aren't reported: there is nothing of a game's to lose in them.
pub(super) fn take_all(
    regs: &mut Registers,
    remotes: &[&Shared],
    mut lost: impl FnMut(ConflictField, String, Option<String>, Seen, Seen),
) {
    for remote in remotes {
        let theirs = &remote.registers;
        take(
            &mut regs.custom_statuses,
            &theirs.custom_statuses,
            |_, _, _| {},
        );
        take(
            &mut regs.custom_status_games,
            &theirs.custom_status_games,
            |key, ours, theirs| {
                let (ours, theirs) = (ours.seen(), theirs.seen());
                lost(ConflictField::PlayStatus, key.clone(), None, ours, theirs);
            },
        );
    }
    keep_last(regs);
}

/// `conflicts` with one per game about its status, which is two registers.
pub(super) fn once(mut conflicts: Vec<Conflict>) -> Vec<Conflict> {
    let mut games = BTreeSet::new();
    conflicts.retain(|c| c.field != ConflictField::PlayStatus || games.insert(c.subject.clone()));
    conflicts
}

#[cfg(test)]
#[path = "merge_status_tests.rs"]
mod tests;
