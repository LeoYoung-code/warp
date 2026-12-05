use super::*;
use crate::ai::agent::conversation::AIConversationId;
use crate::ai::agent::task::Task;
use crate::ai::blocklist::BlocklistAIHistoryModel;
use crate::persistence::{model::AgentConversation, AgentConversationHistory};

#[test]
fn projection_preserves_history_fields_and_skips_output_and_attachments() {
    use api::message::{tool_call, Message as Content};

    let task = api::Task {
        id: "root".into(),
        description: "历史标题".into(),
        messages: vec![
            api::Message {
                message: Some(Content::UserQuery(api::message::UserQuery {
                    query: "用户问题".into(),
                    context: Some(api::InputContext {
                        directory: Some(api::input_context::Directory {
                            pwd: "/project/中文".into(),
                            home: "/home/example".into(),
                            ..Default::default()
                        }),
                        selected_text: vec![api::input_context::SelectedText {
                            text: "attachment".repeat(100_000),
                        }],
                        ..Default::default()
                    }),
                    ..Default::default()
                })),
                ..Default::default()
            },
            api::Message {
                message: Some(Content::AgentOutput(api::message::AgentOutput {
                    text: "输出".repeat(100_000),
                })),
                ..Default::default()
            },
            api::Message {
                message: Some(Content::AgentReasoning(api::message::AgentReasoning {
                    reasoning: "推理".repeat(100_000),
                    ..Default::default()
                })),
                ..Default::default()
            },
            api::Message {
                message: Some(Content::ToolCall(api::message::ToolCall {
                    tool: Some(tool_call::Tool::ApplyFileDiffs(tool_call::ApplyFileDiffs {
                        summary: "差异摘要".into(),
                        ..Default::default()
                    })),
                    ..Default::default()
                })),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let projected = HistoryTask::decode(task.encode_to_vec().as_slice())
        .unwrap()
        .into_metadata_task();
    assert_eq!(projected.description, task.description);
    assert_eq!(projected.dependencies, task.dependencies);
    assert_eq!(
        Task::api_task_initial_working_directory(&projected),
        Task::api_task_initial_working_directory(&task)
    );
    assert_eq!(projected.messages.len(), 2);
    assert!(projected.encoded_len() < 1024);
    let Some(Content::UserQuery(query)) = &projected.messages[0].message else {
        panic!("投影应保留用户问题");
    };
    assert_eq!(query.query, "用户问题");
    assert_eq!(query.context.as_ref().unwrap().selected_text.len(), 0);
    let Some(Content::ToolCall(call)) = &projected.messages[1].message else {
        panic!("投影应保留差异摘要");
    };
    let Some(tool_call::Tool::ApplyFileDiffs(diffs)) = &call.tool else {
        panic!("投影应保留差异摘要");
    };
    assert_eq!(diffs.summary, "差异摘要");

    let conv_id = AIConversationId::new();
    let history = AgentConversationHistory(AgentConversation {
        conversation: crate::persistence::model::AgentConversationRecord {
            conversation_id: conv_id.to_string(),
            conversation_data: "{}".into(),
            ..Default::default()
        },
        tasks: vec![projected],
    });
    let mut model = BlocklistAIHistoryModel::new_for_test();
    model.initialize_historical_conversation_summaries(&[history]);
    let metadata = model.get_conversation_metadata(&conv_id).unwrap();
    assert_eq!(metadata.title, "历史标题");
    assert_eq!(metadata.initial_query, "用户问题");
    assert_eq!(
        metadata.initial_working_directory.as_deref(),
        Some("/project/中文")
    );
}

#[test]
fn projection_preserves_passive_filter_dependencies_and_result_directory() {
    use api::message::{system_query, Message as Content};

    let task = api::Task {
        dependencies: Some(api::task::Dependencies {
            parent_task_id: "parent".into(),
        }),
        messages: vec![
            api::Message {
                message: Some(Content::ToolCallResult(api::message::ToolCallResult {
                    context: Some(api::InputContext {
                        directory: Some(api::input_context::Directory {
                            pwd: "/result/directory".into(),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                    ..Default::default()
                })),
                ..Default::default()
            },
            api::Message {
                message: Some(Content::SystemQuery(api::message::SystemQuery {
                    r#type: Some(system_query::Type::AutoCodeDiff(
                        api::message::AutoCodeDiff {
                            query: "被动提示".into(),
                        },
                    )),
                    context: None,
                })),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let projected = HistoryTask::decode(task.encode_to_vec().as_slice())
        .unwrap()
        .into_metadata_task();
    assert_eq!(projected.dependencies, task.dependencies);
    assert_eq!(
        Task::api_task_initial_working_directory(&projected),
        Task::api_task_initial_working_directory(&task)
    );
    assert!(matches!(
        projected.messages[1].message,
        Some(Content::SystemQuery(api::message::SystemQuery {
            r#type: Some(system_query::Type::AutoCodeDiff(_)),
            ..
        }))
    ));
}
