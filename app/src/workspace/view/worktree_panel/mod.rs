//! 工作树工具面板：按仓库显示工作树，并复用终端的 agent 活动状态。
mod model;
mod workspace;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::util::git::run_git_command;
use pathfinder_color::ColorU;
use pathfinder_geometry::vector::Vector2F;
use warp_core::ui::theme::color::internal_colors;
use warp_core::ui::theme::Fill as ThemeFill;
use warp_core::ui::Icon;
use warpui::elements::{
    ChildAnchor, ChildView, ClippedScrollStateHandle, ClippedScrollable, ConstrainedBox, Container,
    CornerRadius, CrossAxisAlignment, Element, Empty, Fill, Flex, Hoverable, MainAxisAlignment,
    MainAxisSize, MouseStateHandle, OffsetPositioning, ParentAnchor, ParentElement,
    ParentOffsetBounds, Radius, SavePosition, ScrollbarWidth, Shrinkable, Stack, Text,
};
use warpui::platform::Cursor;
use warpui::r#async::{SpawnedFutureHandle, Timer};
use warpui::ui_components::components::UiComponent;
use warpui::{AppContext, Entity, SingletonEntity, TypedActionView, View, ViewContext, ViewHandle};

use self::model::{
    aggregate_activity, parse_worktree_porcelain, worktree_containing, Repository, WorktreeActivity,
};
pub use self::model::{AgentActivity, AgentState, TerminalActivity};
use crate::ai::agent::conversation::ConversationStatus;
use crate::appearance::Appearance;
use crate::menu::{self, Menu, MenuItem, MenuItemFields};
use crate::terminal::cli_agent::CLIAgent;
use crate::terminal::cli_agent_sessions::listener::session_supports_rich_status;
use crate::terminal::cli_agent_sessions::CLIAgentSessionsModel;
use crate::terminal::TerminalView;
use crate::ui_components::buttons::icon_button_with_color;
use crate::view_components::DismissibleToast;
use crate::workspace::ToastStack;

const TICK_INTERVAL: Duration = Duration::from_secs(2);
const DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(250);
const GIT_REFRESH_TICKS: u32 = 5;

const HEADER_HEIGHT: f32 = 28.;
const ROW_CORNER_RADIUS: f32 = 4.;
const STATUS_DOT_SIZE: f32 = 8.;
const ICON_SIZE: f32 = 14.;
const WORKTREE_INDENT: f32 = 20.;

#[derive(Clone, Debug, PartialEq)]
pub enum WorktreePanelAction {
    ToggleRepository(PathBuf),
    ClickWorktree(PathBuf),
    DoubleClickWorktree(PathBuf),
    OpenWorktree(PathBuf),
    OpenWorktreeInNewTab(PathBuf),
    OpenWorktreeContextMenu {
        worktree: PathBuf,
        position: Vector2F,
    },
    DeleteWorktree {
        worktree: PathBuf,
        delete_branch: bool,
    },
    NewWorktree(PathBuf),
    AddRepository,
    Refresh,
}

pub enum WorktreePanelEvent {
    RequestTerminalActivity,
    OpenWorktree(PathBuf),
    OpenWorktreeInNewTab(PathBuf),
    NewWorktree { repository: PathBuf },
    AddRepository,
}

#[derive(Default)]
struct RepositoryMouseStates {
    header: MouseStateHandle,
    new_worktree: MouseStateHandle,
}

#[derive(Default)]
struct HeaderMouseStates {
    refresh: MouseStateHandle,
    add_repository: MouseStateHandle,
}

pub struct WorktreePanelView {
    repositories: Vec<Repository>,
    terminals: Vec<TerminalActivity>,
    active_tab_index: usize,
    activity: HashMap<PathBuf, WorktreeActivity>,
    expansion_overrides: HashMap<PathBuf, bool>,
    repository_mouse_states: HashMap<PathBuf, RepositoryMouseStates>,
    worktree_mouse_states: HashMap<PathBuf, MouseStateHandle>,
    header_mouse_states: HeaderMouseStates,
    scroll_state: ClippedScrollStateHandle,
    context_menu: ViewHandle<Menu<WorktreePanelAction>>,
    context_menu_position: Option<Vector2F>,
    position_id: String,
    pending_single_click: Option<SpawnedFutureHandle>,
    is_visible: bool,
    ticks: u32,
    git_refresh_in_flight: bool,
    repository_revision: u64,
}

impl WorktreePanelView {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        let context_menu = ctx.add_typed_action_view(|_| {
            Menu::new()
                .prevent_interaction_with_other_elements()
                .with_drop_shadow()
        });
        ctx.subscribe_to_view(&context_menu, |me, _, event, ctx| {
            if let menu::Event::Close { .. } = event {
                me.context_menu_position = None;
                ctx.notify();
            }
        });
        let view = Self {
            repositories: Vec::new(),
            terminals: Vec::new(),
            active_tab_index: 0,
            activity: HashMap::new(),
            expansion_overrides: HashMap::new(),
            repository_mouse_states: HashMap::new(),
            worktree_mouse_states: HashMap::new(),
            header_mouse_states: HeaderMouseStates::default(),
            scroll_state: ClippedScrollStateHandle::default(),
            context_menu,
            context_menu_position: None,
            position_id: format!("worktree_panel_{}", ctx.view_id()),
            pending_single_click: None,
            is_visible: false,
            ticks: 0,
            git_refresh_in_flight: false,
            repository_revision: 0,
        };
        view.schedule_tick(ctx);
        view
    }

    pub fn set_is_visible(&mut self, is_visible: bool, ctx: &mut ViewContext<Self>) {
        if self.is_visible == is_visible {
            return;
        }
        self.is_visible = is_visible;
        if is_visible {
            ctx.emit(WorktreePanelEvent::RequestTerminalActivity);
            self.refresh_repositories(ctx);
        } else {
            if let Some(pending) = self.pending_single_click.take() {
                pending.abort();
            }
            self.context_menu_position = None;
        }
    }

    fn schedule_tick(&self, ctx: &mut ViewContext<Self>) {
        ctx.spawn(
            async { warpui::r#async::Timer::after(TICK_INTERVAL).await },
            |me, _, ctx| {
                me.tick(ctx);
                me.schedule_tick(ctx);
            },
        );
    }

    // 隐藏面板时不查询 Git，也不采集终端状态。
    fn tick(&mut self, ctx: &mut ViewContext<Self>) {
        if !self.is_visible {
            return;
        }
        ctx.emit(WorktreePanelEvent::RequestTerminalActivity);
        if self.ticks.is_multiple_of(GIT_REFRESH_TICKS) {
            self.refresh_repositories(ctx);
        }
        self.ticks = self.ticks.wrapping_add(1);
    }

    pub fn set_terminal_activity(
        &mut self,
        terminals: Vec<TerminalActivity>,
        active_tab_index: usize,
        ctx: &mut ViewContext<Self>,
    ) {
        if self.terminals == terminals && self.active_tab_index == active_tab_index {
            return;
        }
        let has_unknown_directory = terminals
            .iter()
            .any(|terminal| worktree_containing(&terminal.cwd, &self.repositories).is_none());
        self.terminals = terminals;
        self.active_tab_index = active_tab_index;
        self.activity = aggregate_activity(&self.terminals, &self.repositories);
        if has_unknown_directory {
            self.refresh_repositories(ctx);
        }
        ctx.notify();
    }

    pub fn worktree_containing(&self, cwd: &Path) -> Option<&Path> {
        worktree_containing(cwd, &self.repositories)
    }

    pub fn add_repository(&mut self, path: PathBuf, ctx: &mut ViewContext<Self>) {
        ctx.spawn(
            async move { list_repository(&path).await },
            |me, repository, ctx| {
                if let Some(repository) = repository {
                    me.expansion_overrides.insert(repository.root.clone(), true);
                    let mut repositories = me.repositories.clone();
                    repositories.push(repository);
                    me.set_repositories(repositories, ctx);
                } else {
                    let window_id = ctx.window_id();
                    ToastStack::handle(ctx).update(ctx, |stack, ctx| {
                        stack.add_ephemeral_toast(
                            DismissibleToast::error(crate::t!("worktree-panel-invalid-repository")),
                            window_id,
                            ctx,
                        );
                    });
                }
            },
        );
    }

    pub fn refresh_repositories(&mut self, ctx: &mut ViewContext<Self>) {
        if self.git_refresh_in_flight {
            return;
        }
        let mut seen = HashSet::new();
        let candidates: Vec<PathBuf> = self
            .repositories
            .iter()
            .map(|repository| repository.root.clone())
            .chain(self.terminals.iter().map(|terminal| terminal.cwd.clone()))
            .map(
                |path| match worktree_containing(&path, &self.repositories) {
                    Some(_) => self
                        .repositories
                        .iter()
                        .find(|repository| {
                            repository
                                .worktrees
                                .iter()
                                .any(|worktree| path.starts_with(&worktree.path))
                        })
                        .map(|repository| repository.root.clone())
                        .unwrap_or(path),
                    None => path,
                },
            )
            .filter(|path| seen.insert(path.clone()))
            .collect();

        self.git_refresh_in_flight = true;
        let revision = self.repository_revision;
        ctx.spawn(
            async move {
                let lookups = candidates
                    .into_iter()
                    .map(|path| async move { list_repository(&path).await });
                futures::future::join_all(lookups).await
            },
            move |me, repositories, ctx| {
                me.git_refresh_in_flight = false;
                // 文件选择器可能在查询期间添加了仓库，不能用旧快照把它清掉。
                if revision != me.repository_revision {
                    me.refresh_repositories(ctx);
                    return;
                }
                me.set_repositories(repositories.into_iter().flatten().collect(), ctx);
            },
        );
    }

    fn set_repositories(&mut self, repositories: Vec<Repository>, ctx: &mut ViewContext<Self>) {
        let mut seen = HashSet::new();
        let mut repositories: Vec<Repository> = repositories
            .into_iter()
            .filter(|repository| seen.insert(repository.root.clone()))
            .collect();
        repositories.sort_by_key(|repository| repository.name.to_lowercase());
        if repositories == self.repositories {
            return;
        }

        self.repository_mouse_states
            .retain(|root, _| repositories.iter().any(|r| &r.root == root));
        self.worktree_mouse_states.retain(|path, _| {
            repositories
                .iter()
                .flat_map(|r| &r.worktrees)
                .any(|w| &w.path == path)
        });
        for repository in &repositories {
            self.repository_mouse_states
                .entry(repository.root.clone())
                .or_default();
            for worktree in &repository.worktrees {
                self.worktree_mouse_states
                    .entry(worktree.path.clone())
                    .or_default();
            }
        }

        self.repositories = repositories;
        self.repository_revision = self.repository_revision.wrapping_add(1);
        self.activity = aggregate_activity(&self.terminals, &self.repositories);
        ctx.notify();
    }

    fn remove_worktree(
        &mut self,
        repository: PathBuf,
        worktree: PathBuf,
        branch_to_delete: Option<String>,
        ctx: &mut ViewContext<Self>,
    ) {
        let window_id = ctx.window_id();
        let worktree_name = worktree
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        ctx.spawn(
            async move {
                let worktree_arg = worktree.to_string_lossy().into_owned();
                let worktree_result =
                    run_git_command(&repository, &["worktree", "remove", &worktree_arg]).await;
                let branch_result = match (&worktree_result, branch_to_delete) {
                    (Ok(_), Some(branch)) => {
                        let result =
                            run_git_command(&repository, &["branch", "-d", "--", &branch]).await;
                        Some(match result {
                            Ok(_) => Ok(branch),
                            Err(error) => Err((branch, error)),
                        })
                    }
                    _ => None,
                };
                (worktree_result, branch_result)
            },
            move |me, (worktree_result, branch_result), ctx| {
                let toast = match (worktree_result, branch_result) {
                    (Ok(_), None) => DismissibleToast::success(crate::t!(
                        "worktree-panel-deleted",
                        name = worktree_name
                    )),
                    (Ok(_), Some(Ok(branch))) => DismissibleToast::success(crate::t!(
                        "worktree-panel-deleted-with-branch",
                        name = worktree_name,
                        branch = branch
                    )),
                    (Ok(_), Some(Err((branch, error)))) => DismissibleToast::error(crate::t!(
                        "worktree-panel-branch-kept",
                        name = worktree_name,
                        branch = branch,
                        error = git_error_message(&error)
                    )),
                    (Err(error), _) => DismissibleToast::error(crate::t!(
                        "worktree-panel-delete-error",
                        name = worktree_name,
                        error = git_error_message(&error)
                    )),
                };
                ToastStack::handle(ctx).update(ctx, |toast_stack, ctx| {
                    toast_stack.add_ephemeral_toast(toast, window_id, ctx);
                });
                me.refresh_repositories(ctx);
            },
        );
    }

    fn is_repository_expanded(&self, repository: &Repository) -> bool {
        self.expansion_overrides
            .get(&repository.root)
            .copied()
            .unwrap_or_else(|| {
                repository
                    .worktrees
                    .iter()
                    .any(|worktree| self.activity.contains_key(&worktree.path))
            })
    }

    fn worktree(&self, path: &Path) -> Option<&model::Worktree> {
        self.repositories
            .iter()
            .flat_map(|repository| &repository.worktrees)
            .find(|worktree| worktree.path == path)
    }

    fn is_worktree_selected(&self, worktree: &Path) -> bool {
        self.activity
            .get(worktree)
            .is_some_and(|activity| activity.tab_indices.contains(&self.active_tab_index))
    }
}

fn git_error_message(error: &anyhow::Error) -> String {
    let message = error.to_string();
    message
        .lines()
        .map(str::trim)
        .map(|line| {
            line.strip_prefix("Git command failed:")
                .unwrap_or(line)
                .trim()
        })
        .find_map(|line| line.strip_prefix("fatal:").or(line.strip_prefix("error:")))
        .map(|line| line.trim().to_owned())
        .unwrap_or(message)
}

async fn list_repository(path: &Path) -> Option<Repository> {
    let output = run_git_command(path, &["worktree", "list", "--porcelain", "-z"])
        .await
        .ok()?;
    let worktrees = parse_worktree_porcelain(&output)
        .into_iter()
        .map(|mut worktree| {
            if let Ok(canonical) = std::fs::canonicalize(&worktree.path) {
                worktree.path = canonical;
            }
            worktree
        })
        .collect();
    Repository::from_worktrees(worktrees)
}

pub fn agent_activity_for_terminal(
    terminal_view: &TerminalView,
    app: &AppContext,
) -> Option<AgentActivity> {
    let cli_session = CLIAgentSessionsModel::as_ref(app).session(terminal_view.id());
    let name = match cli_session.map(|session| session.agent) {
        Some(CLIAgent::Unknown) => "Agent".to_owned(),
        Some(agent) => agent.display_name().to_owned(),
        None if terminal_view.is_ambient_agent_session(app) => "Cloud agent".to_owned(),
        None => "Zap Agent".to_owned(),
    };
    // 复用现有 CLI listener 与会话模型，不创建另一套 agent 状态。
    let status = if let Some(session) = cli_session
        .filter(|session| session.listener.is_some() && session_supports_rich_status(session))
    {
        Some(session.status.to_conversation_status())
    } else if cli_session.is_none() || terminal_view.is_ambient_agent_session(app) {
        terminal_view.selected_conversation_status_for_display(app)
    } else {
        None
    };
    let state = match status {
        Some(status) => agent_state(&status),
        None if cli_session.is_some() => AgentState::Running,
        None => return None,
    };
    Some(AgentActivity { name, state })
}

fn agent_state(status: &ConversationStatus) -> AgentState {
    match status {
        ConversationStatus::InProgress => AgentState::Working,
        ConversationStatus::Blocked { .. } => AgentState::NeedsInput,
        ConversationStatus::Success | ConversationStatus::Error | ConversationStatus::Cancelled => {
            AgentState::Idle
        }
    }
}

impl Entity for WorktreePanelView {
    type Event = WorktreePanelEvent;
}

impl TypedActionView for WorktreePanelView {
    type Action = WorktreePanelAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            WorktreePanelAction::ToggleRepository(root) => {
                if let Some(repository) = self.repositories.iter().find(|r| &r.root == root) {
                    let expanded = self.is_repository_expanded(repository);
                    self.expansion_overrides.insert(root.clone(), !expanded);
                    ctx.notify();
                }
            }
            WorktreePanelAction::ClickWorktree(path) => {
                if let Some(pending) = self.pending_single_click.take() {
                    pending.abort();
                }
                let path = path.clone();
                self.pending_single_click = Some(ctx.spawn(
                    async { Timer::after(DOUBLE_CLICK_INTERVAL).await },
                    move |me, _, ctx| {
                        me.pending_single_click = None;
                        ctx.emit(WorktreePanelEvent::OpenWorktree(path));
                    },
                ));
            }
            WorktreePanelAction::DoubleClickWorktree(path) => {
                if let Some(pending) = self.pending_single_click.take() {
                    pending.abort();
                }
                ctx.emit(WorktreePanelEvent::OpenWorktreeInNewTab(path.clone()));
            }
            WorktreePanelAction::OpenWorktree(path) => {
                self.context_menu_position = None;
                ctx.emit(WorktreePanelEvent::OpenWorktree(path.clone()));
            }
            WorktreePanelAction::OpenWorktreeInNewTab(path) => {
                self.context_menu_position = None;
                ctx.emit(WorktreePanelEvent::OpenWorktreeInNewTab(path.clone()));
            }
            WorktreePanelAction::OpenWorktreeContextMenu { worktree, position } => {
                let Some(worktree) = self.worktree(worktree) else {
                    return;
                };
                let mut items = vec![
                    MenuItemFields::new(crate::t!("common-open"))
                        .with_on_select_action(WorktreePanelAction::OpenWorktree(
                            worktree.path.clone(),
                        ))
                        .into_item(),
                    MenuItemFields::new(crate::t!("worktree-panel-open-new-tab"))
                        .with_on_select_action(WorktreePanelAction::OpenWorktreeInNewTab(
                            worktree.path.clone(),
                        ))
                        .into_item(),
                    MenuItem::Separator,
                ];
                if worktree.is_main {
                    items.push(
                        MenuItemFields::new(crate::t!("worktree-panel-delete"))
                            .with_disabled(true)
                            .with_tooltip(crate::t!("worktree-panel-main-protected"))
                            .into_item(),
                    );
                } else {
                    items.push(
                        MenuItemFields::new(crate::t!("worktree-panel-delete"))
                            .with_disabled(self.activity.contains_key(&worktree.path))
                            .with_tooltip(crate::t!("worktree-panel-close-terminals"))
                            .with_on_select_action(WorktreePanelAction::DeleteWorktree {
                                worktree: worktree.path.clone(),
                                delete_branch: false,
                            })
                            .into_item(),
                    );
                    if let Some(branch) = &worktree.branch {
                        items.push(
                            MenuItemFields::new(crate::t!("worktree-panel-delete-branch"))
                                .with_disabled(self.activity.contains_key(&worktree.path))
                                .with_tooltip(crate::t!(
                                    "worktree-panel-delete-branch-tooltip",
                                    branch = branch.as_str()
                                ))
                                .with_on_select_action(WorktreePanelAction::DeleteWorktree {
                                    worktree: worktree.path.clone(),
                                    delete_branch: true,
                                })
                                .into_item(),
                        );
                    }
                }
                self.context_menu.update(ctx, move |menu, ctx| {
                    menu.set_items(items, ctx);
                    ctx.notify();
                });
                self.context_menu_position = Some(*position);
                ctx.notify();
            }
            WorktreePanelAction::DeleteWorktree {
                worktree,
                delete_branch,
            } => {
                self.context_menu_position = None;
                let target = self.repositories.iter().find_map(|repository| {
                    repository
                        .worktrees
                        .iter()
                        .find(|candidate| &candidate.path == worktree && !candidate.is_main)
                        .map(|candidate| (repository.root.clone(), candidate.branch.clone()))
                });
                if let Some((root, branch)) = target {
                    // 仍有终端打开的工作树不删除，避免运行中的命令失去工作目录。
                    if self.activity.contains_key(worktree) {
                        return;
                    }
                    self.remove_worktree(
                        root,
                        worktree.clone(),
                        branch.filter(|_| *delete_branch),
                        ctx,
                    );
                }
                ctx.notify();
            }
            WorktreePanelAction::NewWorktree(repository) => {
                ctx.emit(WorktreePanelEvent::NewWorktree {
                    repository: repository.clone(),
                });
            }
            WorktreePanelAction::AddRepository => ctx.emit(WorktreePanelEvent::AddRepository),
            WorktreePanelAction::Refresh => {
                ctx.emit(WorktreePanelEvent::RequestTerminalActivity);
                self.refresh_repositories(ctx);
            }
        }
    }
}

impl View for WorktreePanelView {
    fn ui_name() -> &'static str {
        "WorktreePanelView"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);

        let mut list = Flex::column().with_main_axis_size(MainAxisSize::Min);
        if self.repositories.is_empty() {
            list.add_child(render_empty_state(appearance));
        }
        for repository in &self.repositories {
            list.add_child(self.render_repository_header(repository, appearance));
            if self.is_repository_expanded(repository) {
                for worktree in &repository.worktrees {
                    list.add_child(self.render_worktree_row(worktree, appearance));
                }
            }
        }

        let theme = appearance.theme();
        let scrollable = ClippedScrollable::vertical(
            self.scroll_state.clone(),
            Container::new(list.finish())
                .with_padding_left(6.)
                .with_padding_right(6.)
                .with_padding_bottom(8.)
                .finish(),
            ScrollbarWidth::Auto,
            theme.nonactive_ui_text_color().into(),
            theme.active_ui_text_color().into(),
            Fill::None,
        )
        .with_overlayed_scrollbar()
        .finish();

        let panel = Flex::column()
            .with_main_axis_size(MainAxisSize::Max)
            .with_child(self.render_header(appearance))
            .with_child(Shrinkable::new(1., scrollable).finish())
            .finish();

        let mut stack = Stack::new();
        stack.add_child(SavePosition::new(panel, &self.position_id).finish());
        if let Some(position) = self.context_menu_position {
            stack.add_positioned_overlay_child(
                ChildView::new(&self.context_menu).finish(),
                OffsetPositioning::offset_from_parent(
                    position,
                    ParentOffsetBounds::WindowByPosition,
                    ParentAnchor::TopLeft,
                    ChildAnchor::TopLeft,
                ),
            );
        }
        stack.finish()
    }
}

impl WorktreePanelView {
    fn render_header(&self, appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        let title = Text::new_inline(
            crate::t!("worktree-panel-title"),
            appearance.ui_font_family(),
            appearance.ui_font_size(),
        )
        .with_color(theme.main_text_color(theme.background()).into())
        .finish();

        let buttons = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(2.)
            .with_child(header_button(
                appearance,
                Icon::Plus,
                crate::t!("worktree-panel-add-repository"),
                self.header_mouse_states.add_repository.clone(),
                WorktreePanelAction::AddRepository,
            ))
            .with_child(header_button(
                appearance,
                Icon::Refresh,
                crate::t!("common-refresh"),
                self.header_mouse_states.refresh.clone(),
                WorktreePanelAction::Refresh,
            ))
            .finish();

        Container::new(
            ConstrainedBox::new(
                Flex::row()
                    .with_main_axis_size(MainAxisSize::Max)
                    .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_child(Shrinkable::new(1., title).finish())
                    .with_child(buttons)
                    .finish(),
            )
            .with_height(HEADER_HEIGHT)
            .finish(),
        )
        .with_padding_left(12.)
        .with_padding_right(6.)
        .finish()
    }

    fn render_repository_header(
        &self,
        repository: &Repository,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let Some(mouse_states) = self.repository_mouse_states.get(&repository.root) else {
            return Empty::new().finish();
        };
        let theme = appearance.theme();
        let sub_text = theme.sub_text_color(theme.background());
        let expanded = self.is_repository_expanded(repository);
        let chevron = sized_icon(
            if expanded {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            },
            sub_text,
        );
        let name = Text::new_inline(
            repository.name.clone(),
            appearance.ui_font_family(),
            appearance.ui_font_size(),
        )
        .with_color(theme.main_text_color(theme.background()).into())
        .finish();
        let count = Text::new_inline(
            repository.worktrees.len().to_string(),
            appearance.ui_font_family(),
            appearance.ui_font_size() - 2.,
        )
        .with_color(sub_text.into())
        .finish();
        let new_worktree_button = header_button(
            appearance,
            Icon::Plus,
            crate::t!("worktree-panel-new"),
            mouse_states.new_worktree.clone(),
            WorktreePanelAction::NewWorktree(repository.root.clone()),
        );

        let content = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(6.)
            .with_child(chevron)
            .with_child(Shrinkable::new(1., name).finish())
            .with_child(count)
            .with_child(new_worktree_button)
            .finish();
        let root = repository.root.clone();
        Hoverable::new(mouse_states.header.clone(), move |state| {
            let mut container = Container::new(content)
                .with_padding_left(6.)
                .with_padding_right(2.)
                .with_padding_top(3.)
                .with_padding_bottom(3.)
                .with_margin_top(6.)
                .with_corner_radius(CornerRadius::with_all(Radius::Pixels(ROW_CORNER_RADIUS)));
            if state.is_hovered() {
                container = container.with_background(internal_colors::fg_overlay_1(theme));
            }
            container.finish()
        })
        .on_click(move |ctx, _, _| {
            ctx.dispatch_typed_action(WorktreePanelAction::ToggleRepository(root.clone()));
        })
        .with_cursor(Cursor::PointingHand)
        .finish()
    }

    fn render_worktree_row(
        &self,
        worktree: &model::Worktree,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let Some(mouse_state) = self.worktree_mouse_states.get(&worktree.path) else {
            return Empty::new().finish();
        };
        let theme = appearance.theme();
        let sub_text = theme.sub_text_color(theme.background());
        let activity = self.activity.get(&worktree.path);
        let state = activity.and_then(WorktreeActivity::state);
        let is_selected = self.is_worktree_selected(&worktree.path);

        let name = Text::new_inline(
            worktree.display_name(),
            appearance.ui_font_family(),
            appearance.ui_font_size(),
        )
        .with_color(theme.main_text_color(theme.background()).into())
        .finish();
        let subtitle = activity
            .and_then(WorktreeActivity::summary)
            .or_else(|| worktree.is_main.then(|| crate::t!("worktree-panel-main")))
            .or_else(|| activity.map(|_| crate::t!("worktree-panel-open")));

        let mut text_column = Flex::column()
            .with_main_axis_size(MainAxisSize::Min)
            .with_child(name);
        if let Some(subtitle) = subtitle {
            text_column.add_child(
                Text::new_inline(
                    subtitle,
                    appearance.ui_font_family(),
                    appearance.ui_font_size() - 2.,
                )
                .with_color(sub_text.into())
                .finish(),
            );
        }

        let leading_icon = sized_icon(
            if worktree.is_main {
                Icon::Folder
            } else {
                Icon::GitBranch
            },
            sub_text,
        );
        let content = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(8.)
            .with_child(leading_icon)
            .with_child(Shrinkable::new(1., text_column.finish()).finish())
            .with_child(status_dot(state, activity.is_some(), appearance))
            .finish();

        let path = worktree.path.clone();
        let double_click_path = worktree.path.clone();
        let context_menu_path = worktree.path.clone();
        let position_id = self.position_id.clone();
        Hoverable::new(mouse_state.clone(), move |hover| {
            let mut container = Container::new(content)
                .with_padding_left(WORKTREE_INDENT)
                .with_padding_right(8.)
                .with_padding_top(4.)
                .with_padding_bottom(4.)
                .with_corner_radius(CornerRadius::with_all(Radius::Pixels(ROW_CORNER_RADIUS)));
            if is_selected {
                container = container.with_background(internal_colors::fg_overlay_3(theme));
            } else if hover.is_hovered() {
                container = container.with_background(internal_colors::fg_overlay_1(theme));
            }
            container.finish()
        })
        .on_click(move |ctx, _, _| {
            ctx.dispatch_typed_action(WorktreePanelAction::ClickWorktree(path.clone()));
        })
        .on_double_click(move |ctx, _, _| {
            ctx.dispatch_typed_action(WorktreePanelAction::DoubleClickWorktree(
                double_click_path.clone(),
            ));
        })
        .on_right_click(move |ctx, _, position| {
            let Some(panel_bounds) = ctx.element_position_by_id(&position_id) else {
                return;
            };
            ctx.dispatch_typed_action(WorktreePanelAction::OpenWorktreeContextMenu {
                worktree: context_menu_path.clone(),
                position: position - panel_bounds.origin(),
            });
        })
        .with_cursor(Cursor::PointingHand)
        .finish()
    }
}

fn render_empty_state(appearance: &Appearance) -> Box<dyn Element> {
    let theme = appearance.theme();
    Container::new(
        Text::new(
            crate::t!("worktree-panel-empty"),
            appearance.ui_font_family(),
            appearance.ui_font_size() - 1.,
        )
        .with_color(theme.sub_text_color(theme.background()).into())
        .finish(),
    )
    .with_padding_left(6.)
    .with_padding_right(6.)
    .with_padding_top(8.)
    .finish()
}

fn sized_icon(icon: Icon, color: ThemeFill) -> Box<dyn Element> {
    ConstrainedBox::new(icon.to_warpui_icon(color).finish())
        .with_width(ICON_SIZE)
        .with_height(ICON_SIZE)
        .finish()
}

fn header_button(
    appearance: &Appearance,
    icon: Icon,
    tooltip: String,
    mouse_state: MouseStateHandle,
    action: WorktreePanelAction,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    let ui_builder = appearance.ui_builder().clone();
    icon_button_with_color(
        appearance,
        icon,
        false,
        mouse_state,
        theme.sub_text_color(theme.background()),
    )
    .with_tooltip(move || ui_builder.tool_tip(tooltip.clone()).build().finish())
    .build()
    .on_click(move |ctx, _, _| {
        ctx.dispatch_typed_action(action.clone());
    })
    .with_cursor(Cursor::PointingHand)
    .finish()
}

fn status_dot(
    state: Option<AgentState>,
    has_open_terminal: bool,
    appearance: &Appearance,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    let color: Option<ColorU> = match state {
        Some(AgentState::Working) => Some(theme.ansi_fg_magenta()),
        Some(AgentState::NeedsInput) => Some(theme.ansi_fg_yellow()),
        Some(AgentState::Running) => Some(theme.ansi_fg_blue()),
        Some(AgentState::Idle) => Some(theme.ansi_fg_green()),
        None if has_open_terminal => Some(internal_colors::neutral_5(theme)),
        None => None,
    };
    let Some(color) = color else {
        return ConstrainedBox::new(Empty::new().finish())
            .with_width(STATUS_DOT_SIZE)
            .with_height(STATUS_DOT_SIZE)
            .finish();
    };
    ConstrainedBox::new(
        Container::new(Empty::new().finish())
            .with_background_color(color)
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(STATUS_DOT_SIZE / 2.)))
            .finish(),
    )
    .with_width(STATUS_DOT_SIZE)
    .with_height(STATUS_DOT_SIZE)
    .finish()
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
