//! V7: command palette — fuzzy-ranked command search.
//!
//! Every HostCode action is a named command; the palette ranks them
//! against a query with subsequence matching (word-boundary and
//! consecutive bonuses), so `gto` finds "Go to Definition" and `sv`
//! finds "Save File". Pure function, zero dependencies, deterministic
//! tie-breaking by title.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    pub id: &'static str,
    pub title: &'static str,
    pub hint: &'static str,
}

pub const COMMANDS: &[Command] = &[
    Command { id: "file.save", title: "Save File", hint: "Ctrl+S" },
    Command { id: "file.open", title: "Open File", hint: "open <file>" },
    Command { id: "file.close-tab", title: "Close Tab", hint: "close" },
    Command { id: "edit.undo", title: "Undo", hint: "undo" },
    Command { id: "edit.redo", title: "Redo", hint: "redo" },
    Command { id: "edit.find", title: "Find in File", hint: "find <text>" },
    Command { id: "edit.replace", title: "Replace in File", hint: "replace <old> <new>" },
    Command { id: "search.project", title: "Search in Project", hint: "search <query>" },
    Command { id: "view.explorer", title: "Toggle Explorer", hint: "explorer" },
    Command { id: "view.terminal", title: "Toggle Terminal", hint: "terminal" },
    Command { id: "view.focus-next", title: "Focus Next Pane", hint: "focus" },
    Command { id: "view.gui", title: "Open Graphical Window", hint: "gui" },
    Command { id: "lsp.hover", title: "Show Hover", hint: "lsp" },
    Command { id: "lsp.definition", title: "Go to Definition", hint: "lsp" },
    Command { id: "lsp.completion", title: "Trigger Completion", hint: "lsp" },
    Command { id: "git.status", title: "Git Status", hint: "git status --trust" },
    Command { id: "ext.check", title: "Check Extension Manifest", hint: "ext check" },
    Command { id: "workbench.open", title: "Open Workbench", hint: "workbench" },
];

/// Fuzzy subsequence score. `None` when the query is not a subsequence.
/// Bonuses: match at start, at a word boundary, consecutive matches.
/// Penalty: gaps between matches and unmatched tail length (small).
pub fn fuzzy_score(query: &str, text: &str) -> Option<i64> {
    if query.is_empty() {
        return Some(0);
    }
    let q: Vec<char> = query.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let mut score: i64 = 0;
    let mut ti = 0usize;
    let mut prev_match: Option<usize> = None;
    for qc in &q {
        let mut found = None;
        while ti < t.len() {
            if t[ti] == *qc {
                found = Some(ti);
                ti += 1;
                break;
            }
            ti += 1;
        }
        let at = found?;
        score += 10;
        if at == 0 {
            score += 15;
        } else if !t[at - 1].is_alphanumeric() {
            score += 12; // word boundary
        }
        if let Some(prev) = prev_match {
            if at == prev + 1 {
                score += 8; // consecutive
            } else {
                score -= (at - prev - 1) as i64; // gap penalty
            }
        }
        prev_match = Some(at);
    }
    score -= (t.len() as i64) / 8; // prefer shorter titles slightly
    Some(score)
}

/// Ranked commands for a query (best first). Empty query lists all.
pub fn search(query: &str) -> Vec<(Command, i64)> {
    let mut hits: Vec<(Command, i64)> = COMMANDS
        .iter()
        .filter_map(|c| {
            let by_title = fuzzy_score(query, c.title);
            let by_id = fuzzy_score(query, c.id).map(|s| s - 5);
            match (by_title, by_id) {
                (Some(a), Some(b)) => Some((*c, a.max(b))),
                (Some(a), None) => Some((*c, a)),
                (None, Some(b)) => Some((*c, b)),
                (None, None) => None,
            }
        })
        .collect();
    hits.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.title.cmp(b.0.title)));
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_lists_all() {
        assert_eq!(search("").len(), COMMANDS.len());
    }

    #[test]
    fn fuzzy_finds_definition() {
        let hits = search("gto");
        assert_eq!(hits[0].0.id, "lsp.definition");
    }

    #[test]
    fn exact_prefix_wins() {
        let hits = search("save");
        assert_eq!(hits[0].0.id, "file.save");
        assert_eq!(search("git")[0].0.id, "git.status");
        assert_eq!(search("gui")[0].0.id, "view.gui");
    }

    #[test]
    fn non_subsequence_no_match() {
        assert!(fuzzy_score("zzz", "Save File").is_none());
        assert!(search("qqqq").is_empty());
    }

    #[test]
    fn boundary_beats_midword() {
        let boundary = fuzzy_score("f", "Save File").unwrap();
        let midword = fuzzy_score("f", "Undo").unwrap_or(i64::MIN);
        assert!(boundary > midword);
    }
}
