use chrono::Local;

use super::*;
use crate::ai::agent::api::MaybeAIAgentOutputMessage;
use crate::ai::llms::LLMId;

fn message(text: &str, reasoning: bool) -> api::Message {
    api::Message {
        id: "message-1".to_owned(),
        task_id: "task-1".to_owned(),
        server_message_data: "保留的元数据".to_owned(),
        message: Some(if reasoning {
            Message::AgentReasoning(api::message::AgentReasoning {
                reasoning: text.to_owned(),
                finished_duration: Some(prost_types::Duration {
                    seconds: 2,
                    nanos: 0,
                }),
            })
        } else {
            Message::AgentOutput(api::message::AgentOutput {
                text: text.to_owned(),
            })
        }),
        ..Default::default()
    }
}

fn converted(message: &api::Message, task_id: &TaskId) -> AIAgentOutputMessage {
    let result = message
        .clone()
        .to_client_output_message(ConversionParams {
            task_id,
            current_todo_list: None,
            active_code_review: None,
        })
        .unwrap();
    let MaybeAIAgentOutputMessage::Message(message) = result else {
        panic!("缺少渲染消息");
    };
    message
}

fn task_with_message(message: api::Message) -> (Task, AIAgentExchangeId) {
    let task_id = TaskId::new("task-1".to_owned());
    let exchange = AIAgentExchange {
        id: AIAgentExchangeId::new(),
        input: vec![],
        output_status: AIAgentOutputStatus::Streaming {
            output: Some(Shared::new(AIAgentOutput {
                messages: vec![converted(&message, &task_id)],
                ..Default::default()
            })),
        },
        added_message_ids: HashSet::new(),
        start_time: Local::now(),
        finish_time: None,
        time_to_first_token_ms: None,
        working_directory: None,
        model_id: LLMId::from(""),
        request_cost: None,
        coding_model_id: LLMId::from(""),
        cli_agent_model_id: LLMId::from(""),
        computer_use_model_id: LLMId::from(""),
        response_initiator: None,
    };
    let exchange_id = exchange.id;
    let task = Task::new_restored_root(
        api::Task {
            id: task_id.to_string(),
            messages: vec![message],
            ..Default::default()
        },
        [exchange].into_iter(),
    );
    (task, exchange_id)
}

fn assert_matches_generic(task: &Task, expected: &api::Message) {
    assert_eq!(&task.source().unwrap().messages[0], expected);
    let output = task.exchanges[0].output_status.output().unwrap().get();
    assert_eq!(output.messages[0], converted(expected, task.id()));
}

#[test]
fn streaming_text_append_matches_field_mask_and_full_markdown_conversion() {
    for reasoning in [false, true] {
        let mut expected = message("前文\n", reasoning);
        let (mut task, exchange_id) = task_with_message(expected.clone());
        let path = if reasoning {
            "agent_reasoning.reasoning"
        } else {
            "agent_output.text"
        };
        for chunk in [
            "```rust\n",
            "fn main() {",
            "}\n```",
            "\n",
            "尾部 **加",
            "粗**",
            "\n|A|B|\n|---|---|\n|1|2|",
        ] {
            let mut patch = message(chunk, reasoning);
            patch.server_message_data = "不应覆盖".to_owned();
            if let Some(Message::AgentReasoning(patch)) = &mut patch.message {
                patch.finished_duration = None;
            }
            let mask = FieldMask {
                paths: vec![path.to_owned()],
            };
            expected = FieldMaskOperation::append(
                &api::MESSAGE_DESCRIPTOR,
                &expected,
                &patch,
                mask.clone(),
            )
            .apply()
            .unwrap();
            task.append_to_message_content(patch, exchange_id, None, None, mask)
                .unwrap();
            assert_matches_generic(&task, &expected);
        }
    }
}

#[test]
fn streaming_text_append_invalidates_cache_after_message_replacement() {
    let initial = message("前文\n```\ncode\n```\n", false);
    let (mut task, exchange_id) = task_with_message(initial);
    let mask = FieldMask {
        paths: vec!["agent_output.text".to_owned()],
    };
    task.append_to_message_content(
        message("tail", false),
        exchange_id,
        None,
        None,
        mask.clone(),
    )
    .unwrap();
    task.upsert_message(
        message("替换后", false),
        exchange_id,
        None,
        None,
        mask.clone(),
        false,
    )
    .unwrap();
    task.append_to_message_content(message("继续", false), exchange_id, None, None, mask)
        .unwrap();
    assert_matches_generic(&task, &message("替换后继续", false));
}

#[test]
fn streaming_text_append_preserves_duplicate_and_unknown_mask_semantics() {
    let mut expected = message("initial", false);
    let (mut task, exchange_id) = task_with_message(expected.clone());
    for paths in [
        vec!["agent_output.text", "agent_output.text"],
        vec!["unknown_field"],
    ] {
        let patch = message("追加", false);
        let mask = FieldMask {
            paths: paths.into_iter().map(str::to_owned).collect(),
        };
        expected =
            FieldMaskOperation::append(&api::MESSAGE_DESCRIPTOR, &expected, &patch, mask.clone())
                .apply()
                .unwrap();
        task.append_to_message_content(patch, exchange_id, None, None, mask)
            .unwrap();
        assert_matches_generic(&task, &expected);
    }
}

#[test]
fn streaming_text_append_rebuilds_cache_when_messages_interleave() {
    let mut expected = message("正文\n```\ncode\n```\n", false);
    let (mut task, exchange_id) = task_with_message(expected.clone());
    let mut reasoning = message("思考\n```\nreason\n```\n", true);
    reasoning.id = "message-2".to_owned();
    task.add_messages(vec![reasoning], exchange_id, None, None, false)
        .unwrap();
    let mask = FieldMask {
        paths: vec!["agent_output.text".to_owned()],
    };
    task.append_to_message_content(
        message("first", false),
        exchange_id,
        None,
        None,
        mask.clone(),
    )
    .unwrap();
    expected = message("正文\n```\ncode\n```\nfirst", false);
    let mut patch = message("继续思考", true);
    patch.id = "message-2".to_owned();
    task.append_to_message_content(
        patch,
        exchange_id,
        None,
        None,
        FieldMask {
            paths: vec!["agent_reasoning.reasoning".to_owned()],
        },
    )
    .unwrap();
    task.append_to_message_content(message("second", false), exchange_id, None, None, mask)
        .unwrap();
    if let Some(Message::AgentOutput(output)) = &mut expected.message {
        output.text.push_str("second");
    }
    assert_matches_generic(&task, &expected);
}
