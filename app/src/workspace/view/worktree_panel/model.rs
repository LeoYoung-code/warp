//! 工作树列表、最深目录归属及终端活动汇总。
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worktree {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub is_main: bool,
}

impl Worktree {
    pub fn display_name(&self) -> String {
        match &self.branch {
            Some(branch) => branch.clone(),
            None => self
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| self.path.display().to_string()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    pub root: PathBuf,
    pub name: String,
    pub worktrees: Vec<Worktree>,
}

impl Repository {
    pub fn from_worktrees(worktrees: Vec<Worktree>) -> Option<Self> {
        let root = worktrees.iter().find(|w| w.is_main)?.path.clone();
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());
        Some(Self {
            root,
            name,
            worktrees,
        })
    }
}

pub fn parse_worktree_porcelain(output: &str) -> Vec<Worktree> {
    let mut worktrees = Vec::new();
    let nul_delimited = output.contains('\0');
    let separator = if nul_delimited { "\0\0" } else { "\n\n" };
    for (index, record) in output
        .split(separator)
        .filter(|record| !record.trim().is_empty())
        .enumerate()
    {
        let mut path = None;
        let mut branch = None;
        let mut is_bare = false;
        for line in record.split(if nul_delimited { '\0' } else { '\n' }) {
            if let Some(value) = line.strip_prefix("worktree ") {
                path = Some(PathBuf::from(value));
            } else if let Some(value) = line.strip_prefix("branch ") {
                branch = Some(
                    value
                        .strip_prefix("refs/heads/")
                        .unwrap_or(value)
                        .to_owned(),
                );
            } else if line == "bare" {
                is_bare = true;
            }
        }
        if is_bare {
            continue;
        }
        if let Some(path) = path {
            worktrees.push(Worktree {
                path,
                branch,
                is_main: index == 0,
            });
        }
    }
    worktrees
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AgentState {
    Idle,
    Running,
    Working,
    NeedsInput,
}

impl AgentState {
    pub fn label(self) -> String {
        match self {
            AgentState::Idle => crate::t!("worktree-panel-idle"),
            AgentState::Running => crate::t!("worktree-panel-active"),
            AgentState::Working => crate::t!("worktree-panel-working"),
            AgentState::NeedsInput => crate::t!("worktree-panel-needs-input"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentActivity {
    pub name: String,
    pub state: AgentState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalActivity {
    pub tab_index: usize,
    pub cwd: PathBuf,
    pub agent: Option<AgentActivity>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorktreeActivity {
    pub agents: Vec<AgentActivity>,
    pub tab_indices: Vec<usize>,
}

impl WorktreeActivity {
    pub fn state(&self) -> Option<AgentState> {
        self.agents.iter().map(|agent| agent.state).max()
    }

    pub fn summary(&self) -> Option<String> {
        let state = self.state()?;
        let who = match self.agents.as_slice() {
            [agent] => agent.name.clone(),
            agents => crate::t!(
                "worktree-panel-agent-count",
                count = agents.len().to_string()
            ),
        };
        Some(format!("{who} · {}", state.label()))
    }
}

pub fn worktree_containing<'a>(cwd: &Path, repositories: &'a [Repository]) -> Option<&'a Path> {
    repositories
        .iter()
        .flat_map(|repository| &repository.worktrees)
        .filter(|worktree| cwd.starts_with(&worktree.path))
        .max_by_key(|worktree| worktree.path.components().count())
        .map(|worktree| worktree.path.as_path())
}

pub fn aggregate_activity(
    terminals: &[TerminalActivity],
    repositories: &[Repository],
) -> HashMap<PathBuf, WorktreeActivity> {
    let mut activity: HashMap<PathBuf, WorktreeActivity> = HashMap::new();
    for terminal in terminals {
        let Some(worktree) = worktree_containing(&terminal.cwd, repositories) else {
            continue;
        };
        let entry = activity.entry(worktree.to_path_buf()).or_default();
        if !entry.tab_indices.contains(&terminal.tab_index) {
            entry.tab_indices.push(terminal.tab_index);
        }
        if let Some(agent) = &terminal.agent {
            entry.agents.push(agent.clone());
        }
    }
    activity
}

pub(super) fn preferred_worktree_tab(
    active_tab: usize,
    bound_tabs: &[usize],
    matching_tabs: &[usize],
    active_tab_unbound_or_here: bool,
) -> Option<usize> {
    if bound_tabs.contains(&active_tab)
        || (active_tab_unbound_or_here && matching_tabs.contains(&active_tab))
    {
        Some(active_tab)
    } else {
        bound_tabs
            .first()
            .or_else(|| matching_tabs.first())
            .copied()
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
