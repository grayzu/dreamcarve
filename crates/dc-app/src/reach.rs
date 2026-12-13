// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What a Surface Rough could not reach (`docs/specs/phase-7/rest-rough.md`,
//! capabilities 244 to 247): the read-out under a Surface Rough's *Rest
//! of*, and the share of it each smaller bit's rest rough would reach,
//! where a rest rough's bit is chosen.
//!
//! Nothing here is worked out while generating. The window says each
//! frame what it shows ([`App::want_reach`]); what it shows and has no
//! answer for is handed to the shell's reach worker as jobs
//! ([`App::reach_jobs`]), which [`execute`] runs off the window's
//! thread; a job no longer wanted is told to stop
//! ([`App::reach_wants`]). Each answer is kept against a digest of what
//! it read ([`crate::generation::digest`] of the rough, the rest rough's
//! record and the bit's), so it is shown again at once and worked out
//! again only when those change. The last [`KEPT`] are kept.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use dc_job::reach::{Unreached, rest_reach_share, rest_rough_of, surface_unreached};
use dc_library::{Library, LibraryToolId};
use dc_project::{
    Boundary, Operation, OperationId, Project, SurfaceRoughOp, Tool, ToolId, ToolKind, Units,
};

use crate::app::App;
use crate::command::Command;
use crate::generation::Fnv;
use crate::strings::{StrKey, Strings};

/// How many jobs the worker runs at once (capability 246).
pub const MOST_AT_ONCE: usize = 3;

/// How many answers are kept.
pub const KEPT: usize = 64;

/// How many candidate bits *Add rest rough* lists, at most (capability
/// 245).
pub const CANDIDATES: usize = 8;

/// Something the window shows and asks to be worked out.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// What Surface Rough `.0` leaves unreached (capability 244).
    Unreached(OperationId),
    /// The share of what the rough `rest` rests on leaves that `rest`,
    /// cut with `tool`, would reach (capability 245).
    Share {
        /// The rest rough, as it is or as *Add rest rough* would make it.
        rest: Box<SurfaceRoughOp>,
        /// Its bit, in the project or not.
        tool: Box<Tool>,
    },
}

/// What the window shows of an [`Ask`].
#[derive(Debug, Clone, PartialEq)]
pub enum Shown<T> {
    /// Asked for and not yet worked out.
    Working,
    /// Worked out.
    Ready(T),
    /// Nothing to show: not a Surface Rough, or the rough cannot be
    /// worked out (its own problem says why).
    Unavailable,
}

/// One piece of work for the reach worker, and the key its answer is
/// kept under.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    /// The key: a digest of everything the work reads.
    pub key: u64,
    /// The work.
    pub work: Work,
}

/// What a [`Job`] works out.
#[derive(Debug, Clone, PartialEq)]
pub enum Work {
    /// What the rough leaves unreached.
    Unreached(SurfaceRoughOp),
    /// The share of `base`, what the rough `rest` rests on leaves, that
    /// `rest` cut with `tool` would reach.
    Share {
        /// The rest rough.
        rest: SurfaceRoughOp,
        /// Its bit.
        tool: Box<Tool>,
        /// What the rough it rests on leaves.
        base: Arc<Unreached>,
    },
}

/// A job's answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// What a rough leaves unreached.
    Unreached(Arc<Unreached>),
    /// A share, from 0 to 1.
    Share(f64),
    /// It could not be worked out.
    Failed,
    /// It was told to stop: nothing is kept.
    Stopped,
}

/// A job's answer, with the job's key.
#[derive(Debug, Clone, PartialEq)]
pub struct Answered {
    /// The job's key.
    pub key: u64,
    /// What it came to.
    pub answer: Answer,
}

/// Works out `job` on `project`, the snapshot it was handed out for,
/// asking `stop` between steps. Pure; the shell calls it off the
/// window's thread, the test harness inline.
pub fn execute(project: &Project, job: &Job, stop: &mut dyn FnMut() -> bool) -> Answered {
    let answer = match &job.work {
        Work::Unreached(rough) => match surface_unreached(project, rough, stop) {
            Ok(Some(unreached)) => Answer::Unreached(Arc::new(unreached)),
            Ok(None) => Answer::Stopped,
            Err(_) => Answer::Failed,
        },
        Work::Share { rest, tool, base } => {
            match rest_reach_share(project, rest, tool, base, stop) {
                Ok(Some(share)) => Answer::Share(share),
                Ok(None) => Answer::Stopped,
                Err(_) => Answer::Failed,
            }
        }
    };
    Answered {
        key: job.key,
        answer,
    }
}

/// What is wanted this frame, resolved: the key and the work, and for a
/// share the key of the read-out it needs.
#[derive(Debug, Clone, PartialEq)]
struct Wanted {
    key: u64,
    work: Wanting,
}

#[derive(Debug, Clone, PartialEq)]
enum Wanting {
    Unreached(SurfaceRoughOp),
    Share {
        rest: SurfaceRoughOp,
        tool: Box<Tool>,
        base: u64,
    },
}

/// The reach bookkeeping: what the window wants, what is out, what is
/// kept. Session state, never saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reach {
    kept: BTreeMap<u64, Answer>,
    order: VecDeque<u64>,
    wanted: Vec<Wanted>,
    in_flight: BTreeSet<u64>,
}

impl Reach {
    fn keep(&mut self, key: u64, answer: Answer) {
        if self.kept.insert(key, answer).is_none() {
            self.order.push_back(key);
        }
        while self.order.len() > KEPT {
            if let Some(old) = self.order.pop_front() {
                self.kept.remove(&old);
            }
        }
    }
}

/// The Surface Rough `id` of `project`.
fn rough_of<'p>(project: &'p Project, id: &OperationId) -> Option<&'p SurfaceRoughOp> {
    project.operations.iter().find_map(|o| match o {
        Operation::SurfaceRough(rough) if &rough.id == id => Some(rough),
        _ => None,
    })
}

impl App {
    /// The digest of what operation `op`'s generator reads: the current
    /// snapshot's, else worked out.
    fn reach_digest(&self, op: &OperationId) -> u64 {
        self.generation()
            .digest(op)
            .unwrap_or_else(|| crate::generation::digest(self.project(), op))
    }

    /// The key of what Surface Rough `op` leaves unreached.
    fn unreached_key(&self, op: &OperationId) -> u64 {
        let mut hash = Fnv::new();
        hash.put("unreached", &self.reach_digest(op));
        hash.0
    }

    /// The key of the share `rest` cut with `tool` would reach: the
    /// digest of `rest` when the project has it (it covers every
    /// operation before it), else of the rough it rests on, and the two
    /// records.
    fn share_key(&self, rest: &SurfaceRoughOp, tool: &Tool) -> Option<u64> {
        let of = rest.rest_of.as_ref()?;
        let anchor = if rough_of(self.project(), &rest.id).is_some() {
            &rest.id
        } else {
            of
        };
        let mut hash = Fnv::new();
        hash.put("share", &self.reach_digest(anchor));
        hash.put("rest", rest);
        hash.put("tool", tool);
        Some(hash.0)
    }

    /// What Surface Rough `op` leaves unreached, as the window shows it
    /// (capability 244).
    #[must_use]
    pub fn reach_unreached(&self, op: &OperationId) -> Shown<Arc<Unreached>> {
        if rough_of(self.project(), op).is_none() {
            return Shown::Unavailable;
        }
        match self.reach.kept.get(&self.unreached_key(op)) {
            Some(Answer::Unreached(unreached)) => Shown::Ready(Arc::clone(unreached)),
            Some(_) => Shown::Unavailable,
            None => Shown::Working,
        }
    }

    /// The share, a whole percent, that `rest` cut with `tool` would
    /// reach of what the rough it rests on leaves (capability 245).
    #[must_use]
    pub fn reach_share(&self, rest: &SurfaceRoughOp, tool: &Tool) -> Shown<u8> {
        let Some(of) = rest.rest_of.as_ref() else {
            return Shown::Unavailable;
        };
        match self.reach_unreached(of) {
            Shown::Ready(base) if base.regions.is_empty() => return Shown::Ready(0),
            Shown::Ready(_) => {}
            other @ (Shown::Working | Shown::Unavailable) => {
                return match other {
                    Shown::Working => Shown::Working,
                    _ => Shown::Unavailable,
                };
            }
        }
        let Some(key) = self.share_key(rest, tool) else {
            return Shown::Unavailable;
        };
        match self.reach.kept.get(&key) {
            Some(Answer::Share(share)) => Shown::Ready(dc_job::reach::whole_percent(*share)),
            Some(_) => Shown::Unavailable,
            None => Shown::Working,
        }
    }

    /// What the window shows this frame, in the order it shows it: what
    /// was wanted before and is not asked for now is no longer wanted.
    /// A share asks for the read-out it needs first.
    pub fn want_reach(&mut self, asks: &[Ask]) {
        let mut wanted: Vec<Wanted> = Vec::new();
        let push = |wanted: &mut Vec<Wanted>, item: Wanted| {
            if !wanted.iter().any(|w| w.key == item.key) {
                wanted.push(item);
            }
        };
        for ask in asks {
            match ask {
                Ask::Unreached(op) => {
                    if let Some(rough) = rough_of(self.project(), op) {
                        push(
                            &mut wanted,
                            Wanted {
                                key: self.unreached_key(op),
                                work: Wanting::Unreached(rough.clone()),
                            },
                        );
                    }
                }
                Ask::Share { rest, tool } => {
                    let Some(of) = rest.rest_of.as_ref() else {
                        continue;
                    };
                    let (Some(rough), Some(key)) =
                        (rough_of(self.project(), of), self.share_key(rest, tool))
                    else {
                        continue;
                    };
                    let base = self.unreached_key(of);
                    push(
                        &mut wanted,
                        Wanted {
                            key: base,
                            work: Wanting::Unreached(rough.clone()),
                        },
                    );
                    push(
                        &mut wanted,
                        Wanted {
                            key,
                            work: Wanting::Share {
                                rest: rest.as_ref().clone(),
                                tool: tool.clone(),
                                base,
                            },
                        },
                    );
                }
            }
        }
        self.reach.wanted = wanted;
    }

    /// Up to `free` jobs to hand the worker, marked out: what is wanted,
    /// in order, with no answer kept and none out, whose read-out a
    /// share needs is in. A share of a rough that leaves nothing needs
    /// no job.
    pub fn reach_jobs(&mut self, free: usize) -> Vec<Job> {
        let mut jobs = Vec::new();
        for wanted in &self.reach.wanted {
            if jobs.len() >= free {
                break;
            }
            if self.reach.kept.contains_key(&wanted.key)
                || self.reach.in_flight.contains(&wanted.key)
            {
                continue;
            }
            let work = match &wanted.work {
                Wanting::Unreached(rough) => Work::Unreached(rough.clone()),
                Wanting::Share { rest, tool, base } => match self.reach.kept.get(base) {
                    Some(Answer::Unreached(unreached)) if !unreached.regions.is_empty() => {
                        Work::Share {
                            rest: rest.clone(),
                            tool: tool.clone(),
                            base: Arc::clone(unreached),
                        }
                    }
                    _ => continue,
                },
            };
            jobs.push(Job {
                key: wanted.key,
                work,
            });
        }
        for job in &jobs {
            self.reach.in_flight.insert(job.key);
        }
        jobs
    }

    /// Whether the job with `key` is still wanted: the worker stops one
    /// that is not.
    #[must_use]
    pub fn reach_wants(&self, key: u64) -> bool {
        self.reach.wanted.iter().any(|w| w.key == key)
    }

    /// Takes the worker's answer: kept unless it stopped.
    pub fn accept_reach(&mut self, answered: Answered) {
        self.reach.in_flight.remove(&answered.key);
        if answered.answer != Answer::Stopped {
            self.reach.keep(answered.key, answered.answer);
        }
    }

    /// Whether anything wanted has no answer yet, or a job is out.
    #[must_use]
    pub fn reach_busy(&self) -> bool {
        !self.reach.in_flight.is_empty()
            || self.reach.wanted.iter().any(|w| {
                !self.reach.kept.contains_key(&w.key)
                    && match &w.work {
                        Wanting::Unreached(_) => true,
                        Wanting::Share { base, .. } => {
                            !matches!(
                                self.reach.kept.get(base),
                                Some(Answer::Unreached(u)) if u.regions.is_empty()
                            ) && !matches!(self.reach.kept.get(base), Some(Answer::Failed))
                        }
                    }
            })
    }

    /// How many answers are kept.
    #[must_use]
    pub fn reach_kept(&self) -> usize {
        self.reach.kept.len()
    }
}

/// A bit *Add rest rough* offers with its share (capability 245).
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    /// The bit: a project tool, or a library tool as it would be added
    /// to the project (its new id).
    pub tool: Tool,
    /// The library tool it is a copy of, when it is not in the project.
    pub library: Option<LibraryToolId>,
}

/// Whether `a` and `b` are the same kind of cutter.
fn same_cutter(a: &ToolKind, b: &ToolKind) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// The bits *Add rest rough* offers for Surface Rough `of` with a share
/// (capability 245): the end mills and ball noses smaller than its bit,
/// of the project and of `library`, a library tool of the same kind and
/// diameter as one listed left out, the [`CANDIDATES`] largest, largest
/// first (the project's first where sizes are equal). Empty for any
/// other operation.
#[must_use]
pub fn candidates(
    project: &Project,
    library: Option<&Library>,
    of: &OperationId,
) -> Vec<Candidate> {
    let Some(rough) = rough_of(project, of) else {
        return Vec::new();
    };
    let Some(reference_mm) = project
        .tools
        .iter()
        .find(|t| t.id == rough.tool)
        .map(|t| t.diameter_mm)
    else {
        return Vec::new();
    };
    let fits = |tool: &Tool| {
        matches!(tool.cutter, ToolKind::EndMill | ToolKind::BallNose)
            && tool.diameter_mm < reference_mm - 1e-9
    };
    let mut out: Vec<Candidate> = project
        .tools
        .iter()
        .filter(|t| fits(t))
        .map(|t| Candidate {
            tool: t.clone(),
            library: None,
        })
        .collect();
    let mut tools = project.tools.clone();
    for entry in library.map_or(&[][..], |l| l.tools.as_slice()) {
        if !fits(&entry.tool) {
            continue;
        }
        let listed = out.iter().any(|c| {
            same_cutter(&c.tool.cutter, &entry.tool.cutter)
                && (c.tool.diameter_mm - entry.tool.diameter_mm).abs() < 1e-6
        });
        if listed {
            continue;
        }
        let copy = dc_library::project_copy(&tools, &entry.tool);
        tools.push(copy.clone());
        out.push(Candidate {
            tool: copy,
            library: Some(entry.id.clone()),
        });
    }
    out.sort_by(|a, b| b.tool.diameter_mm.total_cmp(&a.tool.diameter_mm));
    out.truncate(CANDIDATES);
    out
}

/// The rest rough *Add rest rough* would make of `of` with `tool`, under
/// the id it would take: what its share is worked out for.
#[must_use]
pub fn rest_for(project: &Project, of: &OperationId, tool: &ToolId) -> Option<SurfaceRoughOp> {
    let rough = rough_of(project, of)?;
    let taken: Vec<&str> = project.operations.iter().map(|o| o.id().as_str()).collect();
    let id = OperationId::new(crate::command::next_free_id(&taken, "op"));
    Some(rest_rough_of(rough, tool, id))
}

/// The ask for `candidate`'s share in *Add rest rough* of `of`.
#[must_use]
pub fn candidate_ask(project: &Project, of: &OperationId, candidate: &Candidate) -> Option<Ask> {
    Some(Ask::Share {
        rest: Box::new(rest_for(project, of, &candidate.tool.id)?),
        tool: Box::new(candidate.tool.clone()),
    })
}

/// The command *Add rest rough* of `of` runs for `candidate`: a library
/// tool is added with the rest rough, in one step.
#[must_use]
pub fn add_command(of: &OperationId, candidate: &Candidate) -> Command {
    match candidate.library {
        None => Command::AddRestRough {
            of: of.clone(),
            tool: candidate.tool.id.clone(),
        },
        Some(_) => Command::AddRestRoughWithTool {
            of: of.clone(),
            tool: Box::new(candidate.tool.clone()),
        },
    }
}

/// An area as the read-out says it: whole mm², or in² to two decimals.
fn area_said(area_mm2: f64, units: Units) -> String {
    match units {
        Units::Mm => format!("{:.0} mm²", area_mm2),
        Units::Inch => format!("{:.2} in²", area_mm2 / (25.4 * 25.4)),
    }
}

/// The read-out's line (capability 244): "Left unreached: 750 mm² in
/// 309 places", "Nothing left unreached", or that it is being worked
/// out; "This rough cuts nothing" for a rough that cuts nothing at all,
/// with the *Around the model* suggestion when its `boundary` is *To the
/// model's edge* (capability 283); `None` when there is nothing to show.
#[must_use]
pub fn unreached_line(
    strings: &Strings,
    units: Units,
    boundary: &Boundary,
    shown: &Shown<Arc<Unreached>>,
) -> Option<String> {
    match shown {
        Shown::Working => Some(strings.get(StrKey::EditorUnreachedWorking).to_owned()),
        Shown::Unavailable => None,
        Shown::Ready(unreached) if unreached.cuts_nothing => Some(
            strings
                .get(match boundary {
                    Boundary::ToModelEdge => StrKey::EditorUnreachedCutsNothingEdge,
                    _ => StrKey::EditorUnreachedCutsNothing,
                })
                .to_owned(),
        ),
        Shown::Ready(unreached) if unreached.regions.is_empty() => {
            Some(strings.get(StrKey::EditorUnreachedNone).to_owned())
        }
        Shown::Ready(unreached) => {
            let area = area_said(unreached.area_mm2, units);
            Some(strings.fmt(
                StrKey::EditorUnreached,
                &[("area", &area), ("places", &unreached.places.to_string())],
            ))
        }
    }
}

/// A candidate's label (capability 245): its name, marked when it is
/// the library's, and its share: "1/8 in end mill: 58 % of what is
/// left"; its name alone when nothing is shown.
#[must_use]
pub fn share_label(strings: &Strings, name: &str, library: bool, shown: &Shown<u8>) -> String {
    let name = if library {
        strings.fmt(StrKey::OperationsRestLibrary, &[("tool", name)])
    } else {
        name.to_owned()
    };
    match shown {
        Shown::Working => strings.fmt(StrKey::OperationsRestShareWorking, &[("tool", &name)]),
        Shown::Ready(percent) => strings.fmt(
            StrKey::OperationsRestShare,
            &[("tool", &name), ("percent", &percent.to_string())],
        ),
        Shown::Unavailable => name,
    }
}
