//! 将原终端中的 CLI Agent 对话挂载到右侧分屏，保留原视图及消息订阅。

use warpui::{
    elements::{Container, CrossAxisAlignment, Expanded, Flex, MainAxisSize, ParentElement},
    keymap::Context,
    presenter::ChildView,
    text_layout::ClipConfig,
    AppContext, Element, Entity, EntityId, FocusContext, ModelHandle, SingletonEntity,
    TypedActionView, View, ViewContext, ViewHandle, WeakViewHandle,
};

use crate::{
    ai::blocklist::{
        block::cli::CLISubagentView, BlocklistAIHistoryEvent, BlocklistAIHistoryModel,
    },
    app_state::LeafContents,
    appearance::Appearance,
    menu::MenuItem,
    pane_group::{
        focus_state::PaneFocusHandle, BackingView, PaneConfiguration, PaneContent, PaneGroup,
    },
    terminal::{model::block::BlockId, view::TerminalAction, TerminalView},
    view_components::action_button::{ActionButton, ButtonSize, NakedTheme},
};

use super::{
    view::{HeaderContent, HeaderRenderContext, StandardHeader, StandardHeaderOptions},
    DetachType, PaneEvent, PaneHeaderAction, PaneId, PaneView, ShareableLink, ShareableLinkError,
};

pub struct CLISubagentPane {
    view: ViewHandle<PaneView<CLISubagentPaneView>>,
    pane_configuration: ModelHandle<PaneConfiguration>,
    source: WeakViewHandle<TerminalView>,
    block_id: BlockId,
}

impl CLISubagentPane {
    pub fn new(
        source: &ViewHandle<TerminalView>,
        block_id: BlockId,
        conversation: ViewHandle<CLISubagentView>,
        ctx: &mut ViewContext<PaneGroup>,
    ) -> Self {
        let title = source
            .as_ref(ctx)
            .cli_subagent_host(&block_id, ctx)
            .map(|host| format!("{host} · AI"))
            .unwrap_or_else(|| "AI 对话".to_owned());
        let pane_configuration = ctx.add_model(|ctx| {
            let mut configuration = PaneConfiguration::new("");
            configuration.set_title(title.clone(), ctx);
            configuration
        });
        let child = ctx.add_typed_action_view(|ctx| {
            CLISubagentPaneView::new(
                source,
                block_id.clone(),
                conversation,
                title,
                pane_configuration.clone(),
                ctx,
            )
        });
        let view = ctx.add_typed_action_view(|ctx| {
            let pane_id = PaneId::from_cli_subagent_pane_ctx(ctx);
            PaneView::new(pane_id, child, (), pane_configuration.clone(), ctx)
        });
        Self {
            view,
            pane_configuration,
            source: source.downgrade(),
            block_id,
        }
    }

    pub fn source_terminal_id(&self) -> EntityId {
        self.source.id()
    }

    pub fn block_id(&self) -> &BlockId {
        &self.block_id
    }
}

impl PaneContent for CLISubagentPane {
    fn id(&self) -> PaneId {
        PaneId::from_cli_subagent_pane_view(&self.view)
    }

    fn attach(
        &self,
        _group: &PaneGroup,
        focus_handle: PaneFocusHandle,
        ctx: &mut ViewContext<PaneGroup>,
    ) {
        self.view
            .update(ctx, |view, ctx| view.set_focus_handle(focus_handle, ctx));
        let child = self.view.as_ref(ctx).child(ctx);
        let pane_id = self.id();
        ctx.subscribe_to_view(&child, move |group, _, event, ctx| {
            group.handle_pane_event(pane_id, event, ctx);
        });
        ctx.subscribe_to_view(&self.view, move |group, _, event, ctx| {
            group.handle_pane_view_event(pane_id, event, ctx);
        });
    }

    fn detach(
        &self,
        _group: &PaneGroup,
        detach_type: DetachType,
        ctx: &mut ViewContext<PaneGroup>,
    ) {
        let child = self.view.as_ref(ctx).child(ctx);
        ctx.unsubscribe_to_view(&child);
        ctx.unsubscribe_to_view(&self.view);

        if matches!(detach_type, DetachType::Closed) {
            if let Some(source) = self.source.upgrade(ctx) {
                source.update(ctx, |source, ctx| {
                    source.restore_cli_subagent_float(&self.block_id, ctx);
                });
            }
        }
    }

    fn snapshot(&self, _app: &AppContext) -> LeafContents {
        LeafContents::CLISubagent
    }

    fn has_application_focus(&self, ctx: &mut ViewContext<PaneGroup>) -> bool {
        self.view.is_self_or_child_focused(ctx)
    }

    fn focus(&self, ctx: &mut ViewContext<PaneGroup>) {
        self.view
            .as_ref(ctx)
            .child(ctx)
            .update(ctx, BackingView::focus_contents);
    }

    fn shareable_link(
        &self,
        _ctx: &mut ViewContext<PaneGroup>,
    ) -> Result<ShareableLink, ShareableLinkError> {
        Ok(ShareableLink::Base)
    }

    fn pane_configuration(&self) -> ModelHandle<PaneConfiguration> {
        self.pane_configuration.clone()
    }

    fn is_pane_being_dragged(&self, ctx: &AppContext) -> bool {
        self.view.as_ref(ctx).is_being_dragged()
    }
}

pub struct CLISubagentPaneView {
    source: WeakViewHandle<TerminalView>,
    block_id: BlockId,
    conversation: ViewHandle<CLISubagentView>,
    title: String,
    pane_configuration: ModelHandle<PaneConfiguration>,
    restore_button: ViewHandle<ActionButton>,
    focus_handle: Option<PaneFocusHandle>,
}

#[derive(Debug, Clone)]
pub enum CLISubagentPaneAction {
    Restore,
}

impl CLISubagentPaneView {
    fn new(
        source: &ViewHandle<TerminalView>,
        block_id: BlockId,
        conversation: ViewHandle<CLISubagentView>,
        title: String,
        pane_configuration: ModelHandle<PaneConfiguration>,
        ctx: &mut ViewContext<Self>,
    ) -> Self {
        // 输入模式和终端控制状态变化时，重新决定输入框的挂载位置。
        let input_model = source.as_ref(ctx).ai_input_model().clone();
        ctx.observe(&input_model, |me, _, ctx| {
            me.notify_header(ctx);
        });
        let source_configuration = source.as_ref(ctx).pane_configuration().clone();
        ctx.observe(&source_configuration, |me, _, ctx| {
            me.notify_header(ctx);
        });
        ctx.subscribe_to_view(source, |me, _, _, ctx| {
            me.notify_header(ctx);
        });
        let history = BlocklistAIHistoryModel::handle(ctx);
        let conversation_id = conversation.as_ref(ctx).conversation_id();
        ctx.subscribe_to_model(&history, move |me, _, event, ctx| {
            if matches!(event,
                BlocklistAIHistoryEvent::UpdatedStreamingExchange { conversation_id: id, .. }
                | BlocklistAIHistoryEvent::UpdatedConversationStatus { conversation_id: id, .. }
                | BlocklistAIHistoryEvent::AppendedExchange { conversation_id: id, .. }
                if *id == conversation_id
            ) {
                me.notify_header(ctx);
            }
        });
        let restore_button = ctx.add_view(|_| {
            ActionButton::new("收回浮窗", NakedTheme)
                .with_size(ButtonSize::Small)
                .on_click(|ctx| {
                    ctx.dispatch_typed_action(PaneHeaderAction::<
                        TerminalAction,
                        CLISubagentPaneAction,
                    >::CustomAction(
                        CLISubagentPaneAction::Restore
                    ));
                })
        });
        Self {
            source: source.downgrade(),
            block_id,
            conversation,
            title,
            pane_configuration,
            restore_button,
            focus_handle: None,
        }
    }

    fn notify_header(&self, ctx: &mut ViewContext<Self>) {
        self.pane_configuration.update(ctx, |configuration, ctx| {
            configuration.notify_header_content_changed(ctx);
        });
        ctx.notify();
    }
}

impl Entity for CLISubagentPaneView {
    type Event = PaneEvent;
}

impl View for CLISubagentPaneView {
    fn ui_name() -> &'static str {
        "CLISubagentPaneView"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let mut content = Flex::column()
            .with_main_axis_size(MainAxisSize::Max)
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_child(Expanded::new(1., ChildView::new(&self.conversation).finish()).finish());
        if let Some(input) = self.source.upgrade(app).and_then(|source| {
            source
                .as_ref(app)
                .render_cli_subagent_pane_input(&self.block_id, app)
        }) {
            content.add_child(input);
        }
        let mut background = Appearance::as_ref(app).theme().surface_1().into_solid();
        background.a = 255;
        Container::new(content.finish())
            .with_background_color(background)
            .finish()
    }

    fn on_focus(&mut self, focus: &FocusContext, ctx: &mut ViewContext<Self>) {
        if focus.is_self_focused() {
            self.focus_contents(ctx);
        }
    }

    fn keymap_context(&self, app: &AppContext) -> Context {
        self.source
            .upgrade(app)
            .map(|source| source.as_ref(app).keymap_context(app))
            .unwrap_or_else(Self::default_keymap_context)
    }
}

impl TypedActionView for CLISubagentPaneView {
    type Action = TerminalAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            TerminalAction::Close => ctx.emit(PaneEvent::Close),
            TerminalAction::ToggleMaximizePane => ctx.emit(PaneEvent::ToggleMaximized),
            TerminalAction::Copy => {
                if let Some(source) = self.source.upgrade(ctx) {
                    source.update(ctx, |source, ctx| source.handle_action(action, ctx));
                }
            }
            TerminalAction::CtrlC if !self.conversation.as_ref(ctx).is_live() => {
                if let Some(source) = self.source.upgrade(ctx) {
                    source.update(ctx, |source, ctx| {
                        source.handle_action(&TerminalAction::Copy, ctx)
                    });
                }
            }
            action => {
                if let Some(source) = self.source.upgrade(ctx) {
                    if source
                        .as_ref(ctx)
                        .is_cli_subagent_current(&self.block_id, ctx)
                    {
                        source.update(ctx, |source, ctx| source.handle_action(action, ctx));
                    }
                }
            }
        }
    }
}

impl BackingView for CLISubagentPaneView {
    type PaneHeaderOverflowMenuAction = TerminalAction;
    type CustomAction = CLISubagentPaneAction;
    type AssociatedData = ();

    fn handle_pane_header_overflow_menu_action(
        &mut self,
        action: &Self::PaneHeaderOverflowMenuAction,
        ctx: &mut ViewContext<Self>,
    ) {
        self.handle_action(action, ctx);
    }

    fn handle_custom_action(&mut self, action: &Self::CustomAction, ctx: &mut ViewContext<Self>) {
        match action {
            CLISubagentPaneAction::Restore => self.close(ctx),
        }
    }

    fn close(&mut self, ctx: &mut ViewContext<Self>) {
        ctx.emit(PaneEvent::Close);
    }

    fn focus_contents(&mut self, ctx: &mut ViewContext<Self>) {
        let focused_input = self.source.upgrade(ctx).is_some_and(|source| {
            source.update(ctx, |source, ctx| {
                source.focus_cli_subagent_pane_input(&self.block_id, ctx)
            })
        });
        if !focused_input {
            ctx.focus(&self.conversation);
        }
    }

    fn pane_header_overflow_menu_items(
        &self,
        _app: &AppContext,
    ) -> Vec<MenuItem<Self::PaneHeaderOverflowMenuAction>> {
        vec![]
    }

    fn render_header_content(
        &self,
        _ctx: &HeaderRenderContext<'_>,
        app: &AppContext,
    ) -> HeaderContent {
        let source = self.source.upgrade(app);
        let is_live = self.conversation.as_ref(app).is_live() && source.is_some();
        let is_agent_input = source.as_ref().is_some_and(|source| {
            source
                .as_ref(app)
                .ai_input_model()
                .as_ref(app)
                .is_ai_input_enabled()
        });
        let is_generating = BlocklistAIHistoryModel::as_ref(app)
            .conversation(&self.conversation.as_ref(app).conversation_id())
            .is_some_and(|conversation| conversation.status().is_in_progress());
        let status = if !is_live {
            "会话已结束"
        } else if is_generating {
            "生成中"
        } else if !is_agent_input {
            "终端由你控制"
        } else {
            "可继续对话"
        };
        HeaderContent::Standard(StandardHeader {
            title: self.title.clone(),
            title_secondary: Some(status.to_owned()),
            title_style: None,
            title_clip_config: ClipConfig::start(),
            title_max_width: None,
            left_of_title: None,
            right_of_title: None,
            left_of_overflow: Some(ChildView::new(&self.restore_button).finish()),
            options: StandardHeaderOptions {
                always_show_icons: true,
                control_container_width: Some(140.),
                ..Default::default()
            },
        })
    }

    fn set_focus_handle(&mut self, handle: PaneFocusHandle, _ctx: &mut ViewContext<Self>) {
        self.focus_handle = Some(handle);
    }
}
