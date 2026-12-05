//! Provider 请求头值的占位符展开。
//!
//! 仅在发送请求时将精确、区分大小写的 `{conversationId}` 替换为本地会话 ID。
//! 其他花括号内容保持原样，不修改保存的 Provider 配置。

use crate::ai::agent::conversation::AIConversationId;

const CONVERSATION_ID_TOKEN: &str = "conversationId";

/// 当前请求可用于请求头占位符的变量。
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct HeaderVars {
    pub(crate) conversation_id: Option<AIConversationId>,
}

impl HeaderVars {
    pub(crate) fn with_conversation_id(
        mut self,
        conversation_id: Option<AIConversationId>,
    ) -> Self {
        self.conversation_id = conversation_id;
        self
    }
}

/// 展开已支持的变量；忽略空名称、空值以及缺少所需会话 ID 的整行。
pub(crate) fn resolve_headers(
    headers: &[(String, String)],
    vars: &HeaderVars,
) -> Vec<(String, String)> {
    headers
        .iter()
        .filter_map(|(name, value)| {
            if name.trim().is_empty() {
                return None;
            }
            let value = resolve_value(value, vars)?;
            if value.is_empty() {
                return None;
            }
            Some((name.clone(), value))
        })
        .collect()
}

/// 无会话时返回 `None`，避免将空值或不完整值发送给网关。
fn resolve_value(value: &str, vars: &HeaderVars) -> Option<String> {
    let mut resolved = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(open) = rest.find('{') {
        resolved.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('}') else {
            // 未闭合的花括号及其后续内容按字面值保留。
            resolved.push_str(&rest[open..]);
            return Some(resolved);
        };
        let token = &after_open[..close];
        if token == CONVERSATION_ID_TOKEN {
            resolved.push_str(&vars.conversation_id?.to_string());
        } else {
            resolved.push('{');
            resolved.push_str(token);
            resolved.push('}');
        }
        rest = &after_open[close + 1..];
    }
    resolved.push_str(rest);
    Some(resolved)
}

#[cfg(test)]
#[path = "header_vars_tests.rs"]
mod tests;
