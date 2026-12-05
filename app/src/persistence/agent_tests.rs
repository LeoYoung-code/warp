use super::*;
use crate::ai::agent::conversation::AIConversationId;
use crate::app_state::{LeafSnapshot, TabSnapshot, TerminalPaneSnapshot, WindowSnapshot};
use diesel::connection::SimpleConnection;

fn app_state_with_conversation(conv_id: AIConversationId) -> AppState {
    AppState {
        active_window_index: Some(0),
        block_lists: Default::default(),
        running_mcp_servers: vec![],
        windows: vec![WindowSnapshot {
            tabs: vec![TabSnapshot {
                custom_title: None,
                root: PaneNodeSnapshot::Leaf(LeafSnapshot {
                    is_focused: true,
                    custom_vertical_tabs_title: None,
                    contents: LeafContents::Terminal(TerminalPaneSnapshot {
                        uuid: vec![1],
                        cwd: None,
                        shell_launch_data: None,
                        is_active: true,
                        is_read_only: false,
                        input_config: None,
                        llm_model_override: None,
                        active_profile_id: None,
                        conversation_ids_to_restore: vec![conv_id],
                        active_conversation_id: Some(conv_id),
                    }),
                }),
                default_directory_color: None,
                selected_color: Default::default(),
                left_panel: None,
                right_panel: None,
            }],
            active_tab_index: 0,
            bounds: None,
            fullscreen_state: Default::default(),
            quake_mode: false,
            universal_search_width: None,
            warp_ai_width: None,
            voltron_width: None,
            warp_drive_index_width: None,
            left_panel_open: false,
            vertical_tabs_panel_open: false,
            left_panel_width: None,
            right_panel_width: None,
            cli_subagent_width: None,
            cli_subagent_height: None,
            agent_management_filters: None,
            theme_override: None,
        }],
    }
}

#[test]
fn startup_loads_open_conversations_and_children_while_history_remains_loadable() {
    let mut conn = SqliteConnection::establish(":memory:").unwrap();
    conn.batch_execute("CREATE TABLE agent_conversations (
        id INTEGER PRIMARY KEY, conversation_id TEXT NOT NULL UNIQUE,
        conversation_data TEXT NOT NULL, last_modified_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP);
        CREATE TABLE agent_tasks (
        id INTEGER PRIMARY KEY, conversation_id TEXT NOT NULL, task_id TEXT NOT NULL UNIQUE,
        task BLOB NOT NULL, last_modified_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP);")
        .unwrap();
    let parent = AIConversationId::new();
    let child = AIConversationId::new();
    let grandchild = AIConversationId::new();
    let historical = AIConversationId::new();
    let body = "历史正文不得截断".repeat(10_000);
    for (conv_id, parent_id) in [
        (grandchild, Some(child)),
        (child, Some(parent)),
        (parent, None),
        (historical, None),
    ] {
        diesel::insert_into(agent_conversations::table)
            .values(NewAgentConversation {
                conversation_id: conv_id.to_string(),
                conversation_data: serde_json::json!({"parent_conversation_id": parent_id.map(|parent_id| parent_id.to_string())}).to_string(),
            }).execute(&mut conn).unwrap();
        let task = api::Task {
            id: conv_id.to_string(),
            messages: vec![api::Message {
                message: Some(api::message::Message::AgentOutput(
                    api::message::AgentOutput { text: body.clone() },
                )),
                ..Default::default()
            }],
            ..Default::default()
        };
        diesel::insert_into(agent_tasks::table)
            .values(NewAgentTask {
                conversation_id: conv_id.to_string(),
                task_id: task.id.clone(),
                task: task.encode_to_vec(),
            })
            .execute(&mut conn)
            .unwrap();
    }
    let (restored, histories) =
        read_agent_conversations(&mut conn, &app_state_with_conversation(parent)).unwrap();
    assert_eq!(histories.len(), 4);
    assert_eq!(restored.len(), 3);
    assert_eq!(
        restored
            .iter()
            .map(|conversation| conversation.conversation.conversation_id.clone())
            .collect::<HashSet<_>>(),
        HashSet::from([
            parent.to_string(),
            child.to_string(),
            grandchild.to_string()
        ])
    );
    for conversation in &restored {
        let Some(api::message::Message::AgentOutput(output)) =
            &conversation.tasks[0].messages[0].message
        else {
            panic!("活动会话正文应完整恢复");
        };
        assert_eq!(output.text, body);
    }
    assert!(histories
        .iter()
        .all(|history| history.0.tasks[0].messages.is_empty()));
    let loaded = read_agent_conversation_by_id(&mut conn, &historical.to_string())
        .unwrap()
        .unwrap();
    let Some(api::message::Message::AgentOutput(output)) = &loaded.tasks[0].messages[0].message
    else {
        panic!("按需加载应保留历史正文");
    };
    assert_eq!(output.text, body);
    assert_eq!(
        agent_conversations::table
            .count()
            .get_result::<i64>(&mut conn)
            .unwrap(),
        4
    );
}

#[test]
fn startup_restores_ancestors_when_a_child_is_open() {
    let parent = AIConversationId::new();
    let child = AIConversationId::new();
    let records = vec![AgentConversationRecord {
        conversation_id: child.to_string(),
        conversation_data: serde_json::json!({"parent_conversation_id": parent.to_string()})
            .to_string(),
        ..Default::default()
    }];
    assert_eq!(
        conversation_ids_for_startup(&app_state_with_conversation(child), &records),
        HashSet::from([parent.to_string(), child.to_string()])
    );
}
