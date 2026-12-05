//! A singleton model for storing conversations by ID to enable restoration across terminal views.

use std::collections::{HashMap, HashSet};
use warpui::{Entity, SingletonEntity};

use crate::{
    ai::{
        agent::conversation::{AIConversation, AIConversationId},
        blocklist::history_model::convert_persisted_conversation_to_ai_conversation_with_metadata,
    },
    persistence::{model::AgentConversation, AgentConversationHistory},
};

/// Singleton model that holds restored agent conversations on app startup.
///
/// Loading restored conversations into this model is a means of propagating restored data from
/// sqlite (read at startup) to arbitrary consuming locations in the view/model hierarchy without
/// piping it all the way from the root view to the terminal view(s) that require it.
#[derive(Default)]
pub struct RestoredAgentConversations {
    /// All conversations stored by their ID, available for restoration
    conversations: HashMap<AIConversationId, AIConversation>,
    /// 未打开的历史仅保留 ID，恢复其子会话时再从数据库读取完整正文。
    unloaded_conversation_ids: HashSet<AIConversationId>,
}

impl RestoredAgentConversations {
    /// 转换持久化会话; 把转换失败的 conversation_id 收集起来,调用方负责把它们从 sqlite 中清理掉,
    /// 否则下次启动会重复尝试转换并打 warn,白白拖慢启动。
    pub fn new(
        conversations: Vec<AgentConversation>,
        histories: &[AgentConversationHistory],
    ) -> (Self, Vec<String>) {
        let mut conversations_by_id = HashMap::new();
        let mut failed_to_restore = Vec::new();
        for conversation in conversations.into_iter() {
            let conversation_id = conversation.conversation.conversation_id.clone();
            let Some(conversation) =
                convert_persisted_conversation_to_ai_conversation_with_metadata(conversation)
            else {
                log::warn!(
                    "Failed to convert persisted conversation {conversation_id} to AIConversation; will purge from sqlite"
                );
                failed_to_restore.push(conversation_id);
                continue;
            };
            conversations_by_id.insert(conversation.id(), conversation);
        }

        (
            Self {
                unloaded_conversation_ids: histories
                    .iter()
                    .filter_map(|history| {
                        AIConversationId::try_from(history.0.conversation.conversation_id.clone())
                            .ok()
                    })
                    .filter(|conv_id| {
                        !conversations_by_id.contains_key(conv_id)
                            && !failed_to_restore
                                .iter()
                                .any(|failed| *failed == conv_id.to_string())
                    })
                    .collect(),
                conversations: conversations_by_id,
            },
            failed_to_restore,
        )
    }

    /// Gets a reference to a restored conversation without removing it.
    pub fn get_conversation(&self, id: &AIConversationId) -> Option<&AIConversation> {
        self.conversations.get(id)
    }

    /// Removes the restored conversation and returns it, if any.
    pub fn take_conversation(&mut self, id: &AIConversationId) -> Option<AIConversation> {
        if let Some(conversation) = self.conversations.remove(id) {
            return Some(conversation);
        }
        if !self.unloaded_conversation_ids.contains(id) {
            return None;
        }
        #[cfg(feature = "local_fs")]
        {
            let path = crate::persistence::database_file_path();
            let mut conn = crate::persistence::establish_ro_connection(path.to_str()?).ok()?;
            let persisted = crate::persistence::agent::read_agent_conversation_by_id(
                &mut conn,
                &id.to_string(),
            )
            .ok()??;
            let conversation =
                convert_persisted_conversation_to_ai_conversation_with_metadata(persisted)?;
            self.unloaded_conversation_ids.remove(id);
            return Some(conversation);
        }
        #[cfg(not(feature = "local_fs"))]
        None
    }
}

impl Entity for RestoredAgentConversations {
    type Event = ();
}

impl SingletonEntity for RestoredAgentConversations {}

#[cfg(test)]
#[path = "restored_conversations_tests.rs"]
mod tests;
