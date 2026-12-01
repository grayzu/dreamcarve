// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Links (`docs/specs/phase-7/design.md`, "Algorithms → Links";
//! functional spec, capabilities 137 and 139, S27): what the session
//! knows of the files its models were read from. Never saved, and never
//! reading a file itself: a shell stats each file [`Links::to_probe`]
//! names and tells [`Links::seen`] what it found, hashing and reading
//! the file only when asked to.
//!
//! - A stat equal to the last one seen costs nothing more.
//! - A stat that differs is not acted on until a second poll finds the
//!   same one, which is how a file still being written is waited out;
//!   then the shell reads it, and a file that does not read whole is
//!   not offered.
//! - What a file holds is kept by its fingerprint, and a model's
//!   [`SourceState`] is that fingerprint against the one the model
//!   records now. So an update, an undo of one and a relink need
//!   nothing told to the links.
//! - *Ignore* hides the offer of one fingerprint; the warning of S27
//!   stays, since the program is still not the file's.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use dc_job::model::{FileStat, SourceState};
use dc_job::model::{Located, SourceStamp, locate};
use dc_project::{ModelId, Project};

/// What the last look at one file found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Found {
    /// Not looked at yet, or changing between polls.
    #[default]
    Unknown,
    /// It read whole, with this fingerprint.
    Read(SourceStamp),
    /// It is not there.
    Missing,
    /// It is there and does not read.
    Unreadable(String),
}

/// One file, as the session has seen it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Seen {
    /// The last stat.
    stat: Option<FileStat>,
    /// Whether `found` is of that stat: two polls agreed and the file
    /// was read.
    settled: bool,
    /// What the file held when it last settled.
    found: Found,
    /// The fingerprint the user said to ignore.
    ignored: Option<SourceStamp>,
}

/// What the session knows of every source file, by the path a project
/// records: several models of one file share one entry.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Links {
    files: BTreeMap<String, Seen>,
}

impl Links {
    /// The files to stat: each path the project's models record, once,
    /// in the project's order, with where it is
    /// ([`dc_job::model::locate`]). A relative path of a project with no
    /// file yet is left out, and so is a path that is never opened
    /// unasked (a network path, a device, one that leaves the project's
    /// folder): the shell is not handed it, and its models read
    /// [`SourceState::NotFollowed`].
    #[must_use]
    pub fn to_probe(
        &self,
        project: &Project,
        project_dir: Option<&Path>,
    ) -> Vec<(String, PathBuf)> {
        let mut files: Vec<(String, PathBuf)> = Vec::new();
        for source in project.models.iter().filter_map(|m| m.source.as_ref()) {
            if files.iter().any(|(path, _)| *path == source.path) {
                continue;
            }
            if let Located::File(file) = locate(project_dir, &source.path) {
                files.push((source.path.clone(), file));
            }
        }
        files
    }

    /// One poll of the file recorded as `path`: `stat` is what the file
    /// system says of it now, `None` when it is not there. `read` is
    /// called only when this stat differs from the one before the last
    /// and equals the last, that is, when two polls agree on something
    /// new: it hashes the file and reads it as a model, and says why
    /// when it does not read.
    pub fn seen(
        &mut self,
        path: &str,
        stat: Option<FileStat>,
        read: impl FnOnce() -> Result<SourceStamp, String>,
    ) {
        let seen = self.files.entry(path.to_owned()).or_default();
        let Some(stat) = stat else {
            // Gone is gone at once: there is nothing to wait out.
            seen.stat = None;
            seen.settled = true;
            seen.found = Found::Missing;
            return;
        };
        if seen.stat != Some(stat) {
            // New, or still changing: wait for a second poll to agree.
            seen.stat = Some(stat);
            seen.settled = false;
            return;
        }
        if seen.settled {
            return;
        }
        seen.settled = true;
        seen.found = match read() {
            Ok(stamp) => Found::Read(stamp),
            Err(reason) => Found::Unreadable(reason),
        };
    }

    /// What the file the model `id` records was last found to hold, and
    /// the model's source.
    fn found<'a>(
        &'a self,
        project: &'a Project,
        id: &ModelId,
    ) -> Option<(&'a Seen, &'a dc_project::ModelSource)> {
        let source = project
            .models
            .iter()
            .find(|model| model.id == *id)?
            .source
            .as_ref()?;
        Some((self.files.get(&source.path)?, source))
    }

    /// The state of the model `id`'s file against what the model
    /// records. `Same` for a model with no file, and until the file has
    /// been read; `NotFollowed` for a path that is never opened unasked.
    #[must_use]
    pub fn state(&self, project: &Project, id: &ModelId) -> SourceState {
        let source = project
            .models
            .iter()
            .find(|model| model.id == *id)
            .and_then(|model| model.source.as_ref());
        let Some(source) = source else {
            return SourceState::Same;
        };
        // Whatever was seen at such a path, it is not the model's file.
        if let Located::NotFollowed(why) = locate(None, &source.path) {
            return SourceState::NotFollowed(why);
        }
        match self.files.get(&source.path).map(|seen| &seen.found) {
            None | Some(Found::Unknown) => SourceState::Same,
            Some(Found::Read(stamp)) => SourceState::of(source, *stamp),
            Some(Found::Missing) => SourceState::Missing,
            Some(Found::Unreadable(reason)) => SourceState::Unreadable(reason.clone()),
        }
    }

    /// Every model's state, in the project's order: what
    /// [`dc_job::model::source_lines`] reads.
    #[must_use]
    pub fn states(&self, project: &Project) -> Vec<(ModelId, SourceState)> {
        project
            .models
            .iter()
            .map(|model| (model.id.clone(), self.state(project, &model.id)))
            .collect()
    }

    /// The change to offer for the model `id` (*tray.3mf has changed ·
    /// Update · Ignore*): its file's fingerprint when it has changed and
    /// that change is not ignored.
    #[must_use]
    pub fn offered(&self, project: &Project, id: &ModelId) -> Option<SourceStamp> {
        let SourceState::Changed(stamp) = self.state(project, id) else {
            return None;
        };
        let ignored = self.found(project, id).and_then(|(seen, _)| seen.ignored);
        (ignored != Some(stamp)).then_some(stamp)
    }

    /// *Ignore*: the change now offered for the model `id` is not
    /// offered again, for any model of its file. The next change is.
    pub fn ignore(&mut self, project: &Project, id: &ModelId) {
        let Some(stamp) = self.offered(project, id) else {
            return;
        };
        let path = project
            .models
            .iter()
            .find(|model| model.id == *id)
            .and_then(|model| model.source.as_ref())
            .map(|source| source.path.as_str());
        if let Some(seen) = path.and_then(|path| self.files.get_mut(path)) {
            seen.ignored = Some(stamp);
        }
    }

    /// The models to update without asking (capability 139): those whose
    /// file has changed and whose Update automatically switch is on.
    /// None while `exporting`: an update never happens during an export,
    /// and is taken at the first poll after it.
    #[must_use]
    pub fn to_follow(&self, project: &Project, exporting: bool) -> Vec<ModelId> {
        if exporting {
            return Vec::new();
        }
        project
            .models
            .iter()
            .filter(|model| model.source.as_ref().is_some_and(|source| source.follow))
            .filter(|model| matches!(self.state(project, &model.id), SourceState::Changed(_)))
            .map(|model| model.id.clone())
            .collect()
    }
}

/// The warnings of changed sources the Export step shows (S27), in
/// `check`'s words ([`dc_job::model::source_lines`]).
#[must_use]
pub fn source_lines(links: &Links, project: &Project) -> Vec<String> {
    dc_job::model::source_lines(project, &links.states(project))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::panic,
        clippy::expect_used,
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "test code reports failure by panicking"
    )]

    use std::cell::Cell;
    use std::time::{Duration, SystemTime};

    use dc_job::model::{ModelEdit, edit};
    use dc_project::ModelSource;
    use dc_project::test_support::relief_project;

    use super::*;

    /// The file `models/block.stl` as the relief project's `m1` records
    /// it: 684 bytes, the fingerprint `0123456789abcdef`.
    const PATH: &str = "models/block.stl";

    fn recorded() -> SourceStamp {
        SourceStamp {
            bytes: 684,
            fnv1a_64: 0x0123_4567_89ab_cdef,
        }
    }

    fn other() -> SourceStamp {
        SourceStamp {
            bytes: 700,
            fnv1a_64: 0xfeed,
        }
    }

    /// A stat of `bytes` written `seconds` after the epoch.
    fn stat(bytes: u64, seconds: u64) -> Option<FileStat> {
        Some(FileStat {
            bytes,
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)),
        })
    }

    fn block() -> ModelId {
        ModelId::new("m1")
    }

    /// One poll that must not read the file.
    fn poll_unread(links: &mut Links, stat: Option<FileStat>) {
        links.seen(PATH, stat, || panic!("the file is not read"));
    }

    /// One poll; whether the file was read, which gave `read`.
    fn poll(links: &mut Links, stat: Option<FileStat>, read: Result<SourceStamp, String>) -> bool {
        let called = Cell::new(false);
        links.seen(PATH, stat, || {
            called.set(true);
            read
        });
        called.get()
    }

    /// Links that have seen the file hold `stamp`, settled, at `at`.
    fn settled(stamp: SourceStamp, at: Option<FileStat>) -> Links {
        let mut links = Links::default();
        poll_unread(&mut links, at);
        assert!(poll(&mut links, at, Ok(stamp)));
        links
    }

    /// The models' files are probed once a path, where the project's
    /// folder puts them; an unsaved project's relative paths cannot be.
    #[test]
    fn each_file_is_probed_once_from_the_projects_folder() {
        let mut project = relief_project();
        project.models[1].source = Some(ModelSource {
            body: 1,
            ..project.models[0].source.clone().unwrap()
        });
        let links = Links::default();
        let folder = Path::new("work").join("job");
        assert_eq!(
            links.to_probe(&project, Some(&folder)),
            [(PATH.to_owned(), folder.join("models").join("block.stl"))]
        );
        assert!(links.to_probe(&project, None).is_empty());
    }

    /// Acceptance 169: the file rewritten with the same bytes offers
    /// nothing. Its time changes, so it is read once, after two polls
    /// agree; after that the same stat costs nothing.
    #[test]
    fn the_same_bytes_offer_nothing() {
        let project = relief_project();
        let mut links = Links::default();
        assert_eq!(links.state(&project, &block()), SourceState::Same);
        poll_unread(&mut links, stat(684, 10));
        assert!(poll(&mut links, stat(684, 10), Ok(recorded())));
        assert_eq!(links.state(&project, &block()), SourceState::Same);
        assert_eq!(links.offered(&project, &block()), None);
        for _ in 0..3 {
            poll_unread(&mut links, stat(684, 10));
        }
        // Written again, the same bytes.
        poll_unread(&mut links, stat(684, 20));
        assert!(poll(&mut links, stat(684, 20), Ok(recorded())));
        assert_eq!(links.state(&project, &block()), SourceState::Same);
        assert!(source_lines(&links, &project).is_empty());
        // The heightmap has no file: nothing to say of it.
        assert_eq!(
            links.state(&project, &ModelId::new("m2")),
            SourceState::Same
        );
    }

    /// Acceptance 169: a changed file is offered once two polls agree on
    /// its stat, and not before: while it is still being written every
    /// poll finds another length and nothing is read. Offered, it is the
    /// warning of S27 too. Taking it (the model then records the file's
    /// fingerprint) ends both, and going back (an undo) offers it again,
    /// with nothing read meanwhile.
    #[test]
    fn a_change_is_offered_after_two_equal_stats() {
        let project = relief_project();
        let mut links = settled(recorded(), stat(684, 10));
        for (bytes, at) in [(100, 20), (400, 21), (700, 22)] {
            poll_unread(&mut links, stat(bytes, at));
            assert_eq!(links.state(&project, &block()), SourceState::Same);
            assert_eq!(links.offered(&project, &block()), None);
        }
        assert!(poll(&mut links, stat(700, 22), Ok(other())));
        assert_eq!(
            links.state(&project, &block()),
            SourceState::Changed(other())
        );
        assert_eq!(links.offered(&project, &block()), Some(other()));
        let lines = source_lines(&links, &project);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("model_source_changed"), "{lines:?}");
        poll_unread(&mut links, stat(700, 22));

        let mut updated = project.clone();
        let source = updated.models[0].source.as_mut().unwrap();
        source.bytes = other().bytes;
        source.fnv1a_64 = other().hex();
        assert_eq!(links.state(&updated, &block()), SourceState::Same);
        assert!(source_lines(&links, &updated).is_empty());
        assert_eq!(links.offered(&project, &block()), Some(other()));
    }

    /// Capability 137: *a file that is half-written is not offered until
    /// it reads whole*. Two polls agree and the file does not read: it
    /// is not offered, not a warning, and not read again until its stat
    /// changes; then, whole, it is offered.
    #[test]
    fn a_file_that_does_not_read_is_not_offered() {
        let project = relief_project();
        let mut links = settled(recorded(), stat(684, 10));
        poll_unread(&mut links, stat(300, 20));
        assert!(poll(
            &mut links,
            stat(300, 20),
            Err("the file ends inside a triangle".into())
        ));
        assert_eq!(
            links.state(&project, &block()),
            SourceState::Unreadable("the file ends inside a triangle".into())
        );
        assert_eq!(links.offered(&project, &block()), None);
        assert!(source_lines(&links, &project).is_empty());
        assert!(links.to_follow(&project, false).is_empty());
        poll_unread(&mut links, stat(300, 20));
        poll_unread(&mut links, stat(700, 21));
        assert!(poll(&mut links, stat(700, 21), Ok(other())));
        assert_eq!(links.offered(&project, &block()), Some(other()));
    }

    /// Acceptance 169, capability 136: a deleted source is *not found*
    /// at the first poll, with nothing read; it is no warning and no
    /// offer; and when the file is back it is read after two polls, as
    /// any change is.
    #[test]
    fn a_missing_source_is_missing() {
        let project = relief_project();
        let mut links = settled(recorded(), stat(684, 10));
        poll_unread(&mut links, None);
        assert_eq!(links.state(&project, &block()), SourceState::Missing);
        assert_eq!(links.offered(&project, &block()), None);
        assert!(source_lines(&links, &project).is_empty());
        poll_unread(&mut links, None);
        poll_unread(&mut links, stat(684, 30));
        assert_eq!(links.state(&project, &block()), SourceState::Missing);
        assert!(poll(&mut links, stat(684, 30), Ok(recorded())));
        assert_eq!(links.state(&project, &block()), SourceState::Same);
    }

    /// Capability 137: *Ignore* hides the offer of the change it was
    /// pressed on, and the warning of S27 stays, since the program is
    /// still not the file's. The next change is offered.
    #[test]
    fn ignore_lasts_until_the_next_change() {
        let project = relief_project();
        let mut links = settled(recorded(), stat(684, 10));
        poll_unread(&mut links, stat(700, 20));
        assert!(poll(&mut links, stat(700, 20), Ok(other())));
        links.ignore(&project, &block());
        assert_eq!(links.offered(&project, &block()), None);
        assert_eq!(
            links.state(&project, &block()),
            SourceState::Changed(other())
        );
        assert_eq!(source_lines(&links, &project).len(), 1);
        poll_unread(&mut links, stat(700, 20));
        assert_eq!(links.offered(&project, &block()), None);

        let third = SourceStamp {
            bytes: 720,
            fnv1a_64: 0xbeef,
        };
        poll_unread(&mut links, stat(720, 30));
        assert!(poll(&mut links, stat(720, 30), Ok(third)));
        assert_eq!(links.offered(&project, &block()), Some(third));
    }

    /// Acceptance 172, capability 139: with Update automatically on, a
    /// changed source is to be applied without asking, but never during
    /// an export: it waits, and is given at the first poll after. With
    /// the switch off nothing follows, and an ignored change still does
    /// when the switch is on.
    #[test]
    fn following_waits_for_an_export() {
        let project = relief_project();
        let mut links = settled(recorded(), stat(684, 10));
        poll_unread(&mut links, stat(700, 20));
        assert!(poll(&mut links, stat(700, 20), Ok(other())));
        assert!(
            links.to_follow(&project, false).is_empty(),
            "the switch is off"
        );

        let following = edit(&project, &block(), &ModelEdit::Follow(true)).unwrap();
        assert!(links.to_follow(&following, true).is_empty(), "exporting");
        assert_eq!(links.to_follow(&following, false), [block()]);
        links.ignore(&following, &block());
        assert_eq!(links.to_follow(&following, false), [block()]);

        let mut updated = following.clone();
        let source = updated.models[0].source.as_mut().unwrap();
        source.bytes = other().bytes;
        source.fnv1a_64 = other().hex();
        assert!(links.to_follow(&updated, false).is_empty(), "taken");
    }
}

#[cfg(test)]
mod not_followed {
    #![allow(
        clippy::panic,
        clippy::expect_used,
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "test code reports failure by panicking"
    )]

    use dc_job::model::NotFollowed;
    use dc_project::test_support::relief_project;

    use super::*;

    /// The security rule of "Algorithms → Links": a project that
    /// records a network path, a device or a path out of its folder is
    /// never handed to the shell to stat, whatever was seen before; its
    /// model reads *not followed*, which is no offer, no warning and
    /// nothing to follow.
    #[test]
    fn a_path_that_is_not_followed_is_never_probed() {
        let folder = Path::new("work").join("job");
        for (recorded, why) in [
            ("//fileserver/share/block.stl", NotFollowed::Network),
            (r"\\.\COM1", NotFollowed::Device),
            ("../block.stl", NotFollowed::Outside),
        ] {
            let mut project = relief_project();
            let source = project.models[0].source.as_mut().unwrap();
            source.path = recorded.to_owned();
            source.follow = true;
            let id = project.models[0].id.clone();
            let mut links = Links::default();
            assert!(
                links.to_probe(&project, Some(&folder)).is_empty(),
                "{recorded}"
            );
            assert!(links.to_probe(&project, None).is_empty(), "{recorded}");
            assert_eq!(
                links.state(&project, &id),
                SourceState::NotFollowed(why),
                "{recorded}"
            );
            // Even told of a changed file there, it is not followed.
            let stat = Some(FileStat {
                bytes: 9,
                modified: None,
            });
            let other = SourceStamp {
                bytes: 9,
                fnv1a_64: 1,
            };
            links.seen(recorded, stat, || Ok(other));
            links.seen(recorded, stat, || Ok(other));
            assert_eq!(links.state(&project, &id), SourceState::NotFollowed(why));
            assert_eq!(links.offered(&project, &id), None);
            assert!(links.to_follow(&project, false).is_empty());
            assert!(source_lines(&links, &project).is_empty());
        }
    }
}
