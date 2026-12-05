use super::*;
use crate::persistence::model::AgentConversationRecord;

#[test]
fn historical_conversations_remain_lazy_without_being_purged() {
    let conv_id = AIConversationId::new();
    let history = AgentConversationHistory(AgentConversation {
        conversation: AgentConversationRecord {
            conversation_id: conv_id.to_string(),
            ..Default::default()
        },
        tasks: vec![],
    });
    let (mut restored, failed) = RestoredAgentConversations::new(vec![], &[history]);
    assert!(failed.is_empty());
    assert!(restored.conversations.is_empty());
    assert_eq!(restored.unloaded_conversation_ids, HashSet::from([conv_id]));
    assert!(restored
        .take_conversation(&AIConversationId::new())
        .is_none());
    assert_eq!(restored.unloaded_conversation_ids, HashSet::from([conv_id]));
}

#[test]
fn invalid_open_conversations_are_not_retried_as_lazy_history() {
    let conv_id = AIConversationId::new();
    let conversation = AgentConversation {
        conversation: AgentConversationRecord {
            conversation_id: conv_id.to_string(),
            ..Default::default()
        },
        tasks: vec![],
    };
    let history = AgentConversationHistory(conversation.clone());
    let (restored, failed) = RestoredAgentConversations::new(vec![conversation], &[history]);
    assert_eq!(failed, vec![conv_id.to_string()]);
    assert!(restored.unloaded_conversation_ids.is_empty());
    assert!(restored.conversations.is_empty());
}
