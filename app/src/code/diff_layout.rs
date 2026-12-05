use enum_iterator::Sequence;
use serde::{Deserialize, Serialize};
use warp_core::features::FeatureFlag;
use warp_core::report_if_error;
use warp_core::settings::Setting as _;
use warpui::{AppContext, SingletonEntity as _};

use crate::code_review::telemetry_event::{CodeReviewTelemetryEvent, DiffLayoutChangeSource};
use crate::send_telemetry_from_app_ctx;
use crate::settings::CodeSettings;

/// 代码评审面板中的差异布局方式。
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Eq,
    PartialEq,
    Deserialize,
    Serialize,
    Sequence,
    schemars::JsonSchema,
    settings_value::SettingsValue,
)]
#[serde(rename_all = "snake_case")]
#[schemars(
    description = "Layout used to render code review diffs.",
    rename_all = "snake_case"
)]
pub enum DiffLayout {
    /// 统一视图：删除行以内联方式显示在替换内容上方。
    #[default]
    Inline,
    /// 并排视图：左侧显示基线文件，右侧显示修改后的文件。
    SideBySide,
}

impl DiffLayout {
    pub fn is_side_by_side(self) -> bool {
        matches!(self, Self::SideBySide)
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::Inline => Self::SideBySide,
            Self::SideBySide => Self::Inline,
        }
    }

    /// 根据保存的设置计算实际布局。并排布局仅在功能开关启用时生效；保留设置值，以便重新启用开关后恢复。
    pub fn effective(stored: Self) -> Self {
        if FeatureFlag::SideBySideDiffLayout.is_enabled() {
            stored
        } else {
            Self::Inline
        }
    }
}

/// 保存新的差异布局并记录切换。布局未变化时不做操作，保证每次用户切换只产生一条遥测事件。
pub fn switch_diff_layout(to: DiffLayout, source: DiffLayoutChangeSource, ctx: &mut AppContext) {
    let from = *CodeSettings::as_ref(ctx).diff_layout.value();
    if from == to {
        return;
    }
    CodeSettings::handle(ctx).update(ctx, |settings, ctx| {
        report_if_error!(settings.diff_layout.set_value(to, ctx));
    });
    send_telemetry_from_app_ctx!(
        CodeReviewTelemetryEvent::DiffLayoutChanged { from, to, source },
        ctx
    );
}

#[cfg(test)]
#[path = "diff_layout_tests.rs"]
mod tests;
