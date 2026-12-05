//! Logic to determine the working directory for new terminal sessions.

use super::Workspace;
use crate::terminal::available_shells::AvailableShell;
#[cfg(feature = "local_tty")]
use crate::terminal::available_shells::AvailableShells;
use crate::terminal::session_settings::{NewSessionSource, SessionSettings};
use crate::terminal::ShellLaunchData;
use std::path::PathBuf;
use warpui::SingletonEntity;
use warpui::{AppContext, ViewContext, WindowId};

/// 创建标签前采集的会话目录与 shell，供各个分屏按自身 shell 解析目录设置。
#[derive(Debug, Default)]
pub struct NewSessionDirectoryContext {
    working_directory: Option<PathBuf>,
    shell: Option<ShellLaunchData>,
}

impl NewSessionDirectoryContext {
    pub(crate) fn startup_directory(
        &self,
        source: NewSessionSource,
        chosen_shell: Option<&AvailableShell>,
        ctx: &AppContext,
    ) -> Option<PathBuf> {
        cfg_if::cfg_if! {
            if #[cfg(feature = "local_tty")] {
                let is_wsl = new_session_shell(chosen_shell, ctx).wsl_distro().is_some();
            } else {
                let is_wsl = false;
            }
        }
        let previous_directory = same_system(self.shell.as_ref(), chosen_shell, ctx)
            .then(|| self.working_directory.clone())
            .flatten();
        SessionSettings::handle(ctx).read(ctx, |settings, _| {
            settings
                .working_directory_config
                .initial_directory_for_new_session(source, previous_directory, is_wsl)
        })
    }
}

impl Workspace {
    /// Helper function to compute the initial directory for a new session
    /// that is inheriting its initial directory from the active session in
    /// the given workspace.
    fn initial_directory_from_active_session(&self, ctx: &AppContext) -> Option<PathBuf> {
        (!self.tabs.is_empty())
            .then(|| {
                self.active_tab_pane_group().read(ctx, |pane_group, ctx| {
                    pane_group.active_session_id(ctx).and_then(|base_pane_id| {
                        pane_group.startup_path_for_new_session(Some(base_pane_id), ctx)
                    })
                })
            })
            .flatten()
    }

    /// Helper function to retrieve the shell launch data of the active session,
    /// which tells us whether it's a native or WSL session.
    fn shell_launch_info_from_active_session(&self, ctx: &AppContext) -> Option<ShellLaunchData> {
        (!self.tabs.is_empty())
            .then(|| {
                self.active_tab_pane_group().read(ctx, |pane_group, ctx| {
                    pane_group.active_session_id(ctx).and_then(|base_pane_id| {
                        pane_group.launch_data_for_session(base_pane_id, ctx)
                    })
                })
            })
            .flatten()
    }

    /// Helper function to compute the initial directory for a new session.
    /// Returns Some(path) if inheriting the initial directory from an active
    /// session or using the user's custom path setting,
    /// and None if the default startup directory (the user's home directory) should be used.
    pub(super) fn get_new_tab_startup_directory(
        &self,
        new_session_source: NewSessionSource,
        previous_session_window_id: Option<WindowId>,
        chosen_shell: Option<&AvailableShell>,
        ctx: &ViewContext<Self>,
    ) -> Option<PathBuf> {
        self.new_session_directory_context(previous_session_window_id, ctx)
            .startup_directory(new_session_source, chosen_shell, ctx)
    }

    pub(super) fn new_session_directory_context(
        &self,
        previous_session_window_id: Option<WindowId>,
        ctx: &ViewContext<Self>,
    ) -> NewSessionDirectoryContext {
        // Get the Workspace from the window that hosted the previously-active
        // session.
        let active_session_info = match previous_session_window_id {
            // If the previous window is the one hosting this workspace, don't
            // do any indirection through AppContext.
            Some(window_id) if window_id == ctx.window_id() => Some((
                self.initial_directory_from_active_session(ctx),
                self.shell_launch_info_from_active_session(ctx),
            )),
            // Otherwise, lookup the Workspace in that window and query it.
            Some(window_id) => {
                let workspace_handle = ctx
                    .views_of_type::<Workspace>(window_id)
                    .and_then(|views| views.first().cloned());
                workspace_handle.map(|workspace| {
                    workspace.read(ctx, |workspace, ctx| {
                        (
                            workspace.initial_directory_from_active_session(ctx),
                            workspace.shell_launch_info_from_active_session(ctx),
                        )
                    })
                })
            }
            None => None,
        };

        let (working_directory, shell) = active_session_info.unwrap_or_default();
        NewSessionDirectoryContext {
            working_directory,
            shell,
        }
    }
}

/// The shell to be used in the new session,
/// based on the shell explicitly chosen by the user or
/// the default startup shell specified in settings.
#[cfg(feature = "local_tty")]
fn new_session_shell(chosen_shell: Option<&AvailableShell>, ctx: &AppContext) -> AvailableShell {
    chosen_shell.cloned().unwrap_or_else(move || {
        AvailableShells::handle(ctx).read(ctx, |shells, ctx| shells.get_user_preferred_shell(ctx))
    })
}

/// Windows-specific helper function to determine whether the old and
/// new shell sessions will exist in the same system, i.e. whether
/// they're both on native Windows or both in the same WSL distribution.
///
/// Returns `true` if `old_session_launch_data` is `None`.
#[cfg(feature = "local_tty")]
fn same_system(
    old_session_launch_data: Option<&ShellLaunchData>,
    chosen_shell: Option<&AvailableShell>,
    ctx: &AppContext,
) -> bool {
    // If there's no prior session, there is no prior system.
    // We're not crossing a system boundary, so return true.
    let Some(old_launch_data) = old_session_launch_data else {
        return true;
    };

    let wsl_distro = new_session_shell(chosen_shell, ctx).wsl_distro();
    match old_launch_data {
        ShellLaunchData::WSL { distro: old_distro } => {
            wsl_distro.is_some_and(|new_distro| new_distro == *old_distro)
        }
        _ => wsl_distro.is_none(),
    }
}

#[cfg(not(feature = "local_tty"))]
const fn same_system(
    _old_session_launch_data: Option<&ShellLaunchData>,
    _chosen_shell: Option<&AvailableShell>,
    _ctx: &AppContext,
) -> bool {
    true
}
#[cfg(test)]
#[path = "startup_directory_tests.rs"]
mod tests;
