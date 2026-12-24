//! Mission artifacts — HostCode's own review surface for agent work.
//!
//! An agent run should not end as a wall of chat. It ends as reviewable
//! artifacts the owner can accept, reject, or comment on without stopping
//! the next run: a task list, an implementation plan, a diff summary, a
//! proof note (tests / browser evidence), and a walkthrough. This module is
//! the original, dependency-free model behind that surface. It stores no
//! secrets: secret-looking text is refused, never kept.

use std::fmt;

/// Hard bounds so one run can never flood the review surface.
pub const MAX_ARTIFACTS: usize = 64;
pub const MAX_TASKS: usize = 128;
pub const MAX_COMMENTS: usize = 256;
pub const MAX_TEXT_CHARS: usize = 8_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactKind {
    TaskList,
    Plan,
    DiffSummary,
    Proof,
    Walkthrough,
}

impl ArtifactKind {
    pub fn label(self) -> &'static str {
        match self {
            ArtifactKind::TaskList => "Task list",
            ArtifactKind::Plan => "Plan",
            ArtifactKind::DiffSummary => "Changes",
            ArtifactKind::Proof => "Proof",
            ArtifactKind::Walkthrough => "Walkthrough",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewState {
    Pending,
    Accepted,
    Rejected,
    Commented,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    pub id: u64,
    pub kind: ArtifactKind,
    pub title: String,
    pub body: String,
    pub state: ReviewState,
    pub comments: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Todo,
    Doing,
    Done,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionTask {
    pub title: String,
    pub state: TaskState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MissionError {
    EmptyTitle,
    TextTooLong,
    SecretRefused,
    BoardFull,
    UnknownArtifact(u64),
    EmptyComment,
}

impl fmt::Display for MissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MissionError::EmptyTitle => write!(f, "title is empty"),
            MissionError::TextTooLong => write!(f, "text exceeds {MAX_TEXT_CHARS} chars"),
            MissionError::SecretRefused => {
                write!(f, "secret-looking text refused, never stored")
            }
            MissionError::BoardFull => write!(f, "mission board is full (bounded)"),
            MissionError::UnknownArtifact(id) => write!(f, "unknown artifact {id}"),
            MissionError::EmptyComment => write!(f, "comment is empty"),
        }
    }
}

impl std::error::Error for MissionError {}

fn looks_secret(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "api_key",
        "apikey",
        "password=",
        "passwd=",
        "secret=",
        "token=",
        "bearer ",
        "-----begin",
        "sk-",
        "ghp_",
        "github_pat_",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn check_text(text: &str) -> Result<(), MissionError> {
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(MissionError::TextTooLong);
    }
    if looks_secret(text) {
        return Err(MissionError::SecretRefused);
    }
    Ok(())
}

/// One agent mission: its task list plus the artifacts it produced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MissionBoard {
    pub goal: String,
    pub tasks: Vec<MissionTask>,
    pub artifacts: Vec<Artifact>,
    next_id: u64,
}

impl MissionBoard {
    pub fn new(goal: impl Into<String>) -> Result<Self, MissionError> {
        let goal = goal.into();
        if goal.trim().is_empty() {
            return Err(MissionError::EmptyTitle);
        }
        check_text(&goal)?;
        Ok(Self {
            goal,
            tasks: Vec::new(),
            artifacts: Vec::new(),
            next_id: 1,
        })
    }

    pub fn add_task(&mut self, title: impl Into<String>) -> Result<(), MissionError> {
        let title = title.into();
        if title.trim().is_empty() {
            return Err(MissionError::EmptyTitle);
        }
        check_text(&title)?;
        if self.tasks.len() >= MAX_TASKS {
            return Err(MissionError::BoardFull);
        }
        self.tasks.push(MissionTask {
            title,
            state: TaskState::Todo,
        });
        Ok(())
    }

    pub fn set_task_state(&mut self, index: usize, state: TaskState) -> bool {
        match self.tasks.get_mut(index) {
            Some(task) => {
                task.state = state;
                true
            }
            None => false,
        }
    }

    /// (done, total) — honest progress, never inflated.
    pub fn progress(&self) -> (usize, usize) {
        let done = self
            .tasks
            .iter()
            .filter(|t| t.state == TaskState::Done)
            .count();
        (done, self.tasks.len())
    }

    pub fn add_artifact(
        &mut self,
        kind: ArtifactKind,
        title: impl Into<String>,
        body: impl Into<String>,
    ) -> Result<u64, MissionError> {
        let title = title.into();
        let body = body.into();
        if title.trim().is_empty() {
            return Err(MissionError::EmptyTitle);
        }
        check_text(&title)?;
        check_text(&body)?;
        if self.artifacts.len() >= MAX_ARTIFACTS {
            return Err(MissionError::BoardFull);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.artifacts.push(Artifact {
            id,
            kind,
            title,
            body,
            state: ReviewState::Pending,
            comments: Vec::new(),
        });
        Ok(id)
    }

    fn artifact_mut(&mut self, id: u64) -> Result<&mut Artifact, MissionError> {
        self.artifacts
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or(MissionError::UnknownArtifact(id))
    }

    pub fn accept(&mut self, id: u64) -> Result<(), MissionError> {
        self.artifact_mut(id)?.state = ReviewState::Accepted;
        Ok(())
    }

    pub fn reject(&mut self, id: u64) -> Result<(), MissionError> {
        self.artifact_mut(id)?.state = ReviewState::Rejected;
        Ok(())
    }

    /// Commenting queues feedback for the next run; it never halts this one.
    pub fn comment(&mut self, id: u64, text: impl Into<String>) -> Result<(), MissionError> {
        let text = text.into();
        if text.trim().is_empty() {
            return Err(MissionError::EmptyComment);
        }
        check_text(&text)?;
        let artifact = self.artifact_mut(id)?;
        if artifact.comments.len() >= MAX_COMMENTS {
            return Err(MissionError::BoardFull);
        }
        artifact.comments.push(text);
        if artifact.state == ReviewState::Pending {
            artifact.state = ReviewState::Commented;
        }
        Ok(())
    }

    pub fn pending_review(&self) -> usize {
        self.artifacts
            .iter()
            .filter(|a| a.state == ReviewState::Pending || a.state == ReviewState::Commented)
            .count()
    }

    /// A mission is only "ready to close" when every task is done and no
    /// artifact is still waiting on the owner. Blocked work stays open.
    pub fn ready_to_close(&self) -> bool {
        !self.tasks.is_empty()
            && self.tasks.iter().all(|t| t.state == TaskState::Done)
            && self.pending_review() == 0
            && self
                .artifacts
                .iter()
                .all(|a| a.state != ReviewState::Rejected)
    }

    /// Plain-text review card for CLI / GUI / export. No raw log dump.
    pub fn review_card(&self) -> String {
        let (done, total) = self.progress();
        let mut out = format!("Mission: {}\nTasks: {done}/{total} done\n", self.goal);
        for task in &self.tasks {
            let mark = match task.state {
                TaskState::Todo => "[ ]",
                TaskState::Doing => "[~]",
                TaskState::Done => "[x]",
                TaskState::Blocked => "[!]",
            };
            out.push_str(&format!("  {mark} {}\n", task.title));
        }
        for artifact in &self.artifacts {
            let state = match artifact.state {
                ReviewState::Pending => "pending",
                ReviewState::Accepted => "accepted",
                ReviewState::Rejected => "rejected",
                ReviewState::Commented => "commented",
            };
            out.push_str(&format!(
                "- {} #{}: {} ({state}, {} comment(s))\n",
                artifact.kind.label(),
                artifact.id,
                artifact.title,
                artifact.comments.len()
            ));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_flow_accept_comment_reject() {
        let mut board = MissionBoard::new("Ship the home screen").unwrap();
        board.add_task("Plan").unwrap();
        board.add_task("Build").unwrap();
        let plan = board
            .add_artifact(ArtifactKind::Plan, "Plan", "Two steps")
            .unwrap();
        let proof = board
            .add_artifact(ArtifactKind::Proof, "Proof", "cargo test pass")
            .unwrap();
        assert_eq!(board.pending_review(), 2);
        board.comment(plan, "Add a screenshot").unwrap();
        assert_eq!(board.artifacts[0].state, ReviewState::Commented);
        board.accept(plan).unwrap();
        board.accept(proof).unwrap();
        board.set_task_state(0, TaskState::Done);
        board.set_task_state(1, TaskState::Done);
        assert!(board.ready_to_close());
        assert!(board.review_card().contains("2/2 done"));
    }

    #[test]
    fn rejected_or_blocked_never_closes() {
        let mut board = MissionBoard::new("Fix bug").unwrap();
        board.add_task("Fix").unwrap();
        board.set_task_state(0, TaskState::Blocked);
        let diff = board
            .add_artifact(ArtifactKind::DiffSummary, "Changes", "1 file")
            .unwrap();
        board.reject(diff).unwrap();
        assert!(!board.ready_to_close());
    }

    #[test]
    fn secrets_and_bounds_fail_closed() {
        let mut board = MissionBoard::new("Safe").unwrap();
        assert_eq!(
            board.add_artifact(ArtifactKind::Proof, "x", "token=abc"),
            Err(MissionError::SecretRefused)
        );
        assert_eq!(board.add_task("  "), Err(MissionError::EmptyTitle));
        assert_eq!(board.accept(999), Err(MissionError::UnknownArtifact(999)));
    }
}
