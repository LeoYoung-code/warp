use prost::Message;
use warp_multi_agent_api as api;

// 只解码历史列表需要的 protobuf 字段；正文、工具结果和附件由 prost 跳过。
// 标签必须与 multi_agent/v1/task.proto、input_context.proto 保持一致，测试使用真实 Task 编码校验。
#[derive(Clone, Message)]
pub(super) struct HistoryTask {
    #[prost(string, tag = "2")]
    description: String,
    #[prost(message, optional, tag = "3")]
    dependencies: Option<api::task::Dependencies>,
    #[prost(message, repeated, tag = "5")]
    messages: Vec<HistoryMessage>,
}

#[derive(Clone, Message)]
struct HistoryMessage {
    #[prost(oneof = "HistoryContent", tags = "2, 4, 5, 9")]
    content: Option<HistoryContent>,
}

#[derive(Clone, prost::Oneof)]
enum HistoryContent {
    #[prost(message, tag = "2")]
    UserQuery(HistoryUserQuery),
    #[prost(message, tag = "4")]
    ToolCall(HistoryToolCall),
    #[prost(message, tag = "5")]
    ToolCallResult(HistoryToolCallResult),
    #[prost(message, tag = "9")]
    SystemQuery(HistorySystemQuery),
}

#[derive(Clone, Message)]
struct HistoryUserQuery {
    #[prost(string, tag = "1")]
    query: String,
    #[prost(message, optional, tag = "2")]
    context: Option<HistoryContext>,
}

#[derive(Clone, Message)]
struct HistoryToolCall {
    #[prost(message, optional, tag = "6")]
    apply_file_diffs: Option<HistoryFileDiffs>,
}

#[derive(Clone, Message)]
struct HistoryFileDiffs {
    #[prost(string, tag = "1")]
    summary: String,
}

#[derive(Clone, Message)]
struct HistoryToolCallResult {
    #[prost(message, optional, tag = "11")]
    context: Option<HistoryContext>,
}

#[derive(Clone, Message)]
struct HistorySystemQuery {
    #[prost(message, optional, tag = "1")]
    auto_code_diff: Option<()>,
    #[prost(message, optional, tag = "2")]
    context: Option<HistoryContext>,
}

#[derive(Clone, Message)]
struct HistoryContext {
    #[prost(message, optional, tag = "1")]
    directory: Option<HistoryDirectory>,
}

#[derive(Clone, Message)]
struct HistoryDirectory {
    #[prost(string, tag = "1")]
    pwd: String,
}

impl From<HistoryContext> for api::InputContext {
    fn from(value: HistoryContext) -> Self {
        Self {
            directory: value
                .directory
                .map(|directory| api::input_context::Directory {
                    pwd: directory.pwd,
                    ..Default::default()
                }),
            ..Default::default()
        }
    }
}

impl HistoryTask {
    // 返回值仅供历史元数据提取，不可用于恢复会话或写回数据库。
    pub(super) fn into_metadata_task(self) -> api::Task {
        use api::message::{system_query, tool_call, Message as Content};

        let messages = self
            .messages
            .into_iter()
            .filter_map(|message| {
                let content = match message.content? {
                    HistoryContent::UserQuery(query) => {
                        Content::UserQuery(api::message::UserQuery {
                            query: query.query,
                            context: query.context.map(Into::into),
                            ..Default::default()
                        })
                    }
                    HistoryContent::ToolCall(call) => Content::ToolCall(api::message::ToolCall {
                        tool: call.apply_file_diffs.map(|diffs| {
                            tool_call::Tool::ApplyFileDiffs(tool_call::ApplyFileDiffs {
                                summary: diffs.summary,
                                ..Default::default()
                            })
                        }),
                        ..Default::default()
                    }),
                    HistoryContent::ToolCallResult(result) => {
                        Content::ToolCallResult(api::message::ToolCallResult {
                            context: result.context.map(Into::into),
                            ..Default::default()
                        })
                    }
                    HistoryContent::SystemQuery(query) => {
                        Content::SystemQuery(api::message::SystemQuery {
                            r#type: query.auto_code_diff.map(|()| {
                                system_query::Type::AutoCodeDiff(
                                    api::message::AutoCodeDiff::default(),
                                )
                            }),
                            context: query.context.map(Into::into),
                        })
                    }
                };
                Some(api::Message {
                    message: Some(content),
                    ..Default::default()
                })
            })
            .collect();

        api::Task {
            description: self.description,
            dependencies: self.dependencies,
            messages,
            ..Default::default()
        }
    }
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
