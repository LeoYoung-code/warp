use diesel::associations::HasTable;
use diesel::connection::DefaultLoadingMode;
use diesel::{prelude::*, result::Error, SqliteConnection};
use prost::Message;
use std::collections::{HashMap, HashSet};
use warp_multi_agent_api as api;

use super::model::{AgentConversation, AgentConversationData};
use super::AgentConversationHistory;
use crate::app_state::{AppState, LeafContents, PaneNodeSnapshot};
use crate::persistence::model::{AgentConversationRecord, AgentTaskRecord};
use crate::persistence::schema::{self, agent_conversations, agent_tasks};
use history::HistoryTask;

mod history;

/// Maximum size of a single serialized `api::Task` protobuf BLOB stored in
/// `agent_tasks.task`. Tasks exceeding this limit are skipped on both write
/// and read to prevent startup OOM when all task records are loaded at once.
const MAX_TASK_BLOB_BYTES: usize = 10 * 1024 * 1024; // 10 MB

#[derive(Debug, Insertable, AsChangeset)]
#[diesel(table_name = agent_conversations)]
struct NewAgentConversation {
    conversation_id: String,
    conversation_data: String,
}

#[derive(Debug, Insertable, AsChangeset)]
#[diesel(table_name = agent_tasks)]
struct NewAgentTask {
    conversation_id: String,
    task_id: String,
    task: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
pub(super) enum UpsertConversationError {
    #[error("Failed to serialize conversation data: {0:?}")]
    Serialization(#[from] serde_json::Error),
    #[error("Failed to upsert conversation to sqlite: {0:?}")]
    DB(#[from] diesel::result::Error),
}

pub(super) fn upsert_agent_conversation<'a>(
    conn: &mut SqliteConnection,
    conversation_id_param: &str,
    tasks: impl IntoIterator<Item = &'a api::Task>,
    conversation_data_param: AgentConversationData,
) -> Result<(), UpsertConversationError> {
    use diesel::ExpressionMethods;
    use diesel::QueryDsl;
    use schema::agent_conversations::dsl::*;
    use schema::agent_tasks::dsl as tasks_dsl;
    const MAX_PERSISTED_CONVERSATION_COUNT: i64 = 100;

    let serialized_conversation_data = serde_json::to_string(&conversation_data_param)?;

    conn.transaction::<_, Error, _>(|conn| {
        // Upsert the conversation level metadata
        let new_conversation = NewAgentConversation {
            conversation_id: conversation_id_param.to_owned(),
            conversation_data: serialized_conversation_data,
        };

        diesel::insert_into(agent_conversations::table())
            .values(&new_conversation)
            .on_conflict(conversation_id)
            .do_update()
            .set(&new_conversation)
            .execute(conn)?;

        // Upsert each task
        for task in tasks {
            // Check encoded size before allocating the full BLOB to avoid a
            // large heap allocation that is immediately discarded.
            let encoded_len = task.encoded_len();
            if encoded_len > MAX_TASK_BLOB_BYTES {
                log::warn!(
                    "Task {} encoded size is {} bytes (limit {}), skipping persistence to avoid startup OOM",
                    task.id,
                    encoded_len,
                    MAX_TASK_BLOB_BYTES,
                );
                continue;
            }
            let task_binary = task.encode_to_vec();
            let new_task = NewAgentTask {
                conversation_id: conversation_id_param.to_owned(),
                task_id: task.id.clone(),
                task: task_binary,
            };

            if let Err(e) = diesel::insert_into(agent_tasks::table)
                .values(&new_task)
                .on_conflict(tasks_dsl::task_id)
                .do_update()
                .set(&new_task)
                .execute(conn)
            {
                log::warn!("Failed to upsert task {e:?}");
                return Err(e);
            }
        }

        // Prune old conversations if we exceed MAX_PERSISTED_CONVERSATION_COUNT conversations
        let conversation_count: i64 = agent_conversations::table().count().get_result(conn)?;
        if conversation_count > MAX_PERSISTED_CONVERSATION_COUNT {
            // Remove the oldest conversations, keeping only the most recent MAX_PERSISTED_CONVERSATION_COUNT
            let conversations_to_remove: Vec<String> = agent_conversations::table()
                .order(last_modified_at.asc())
                .limit(conversation_count - MAX_PERSISTED_CONVERSATION_COUNT)
                .select(conversation_id)
                .load(conn)?;

            delete_agent_conversations(conn, conversations_to_remove)?;
        }

        Ok(())
    })?;

    Ok(())
}

pub(super) fn read_agent_conversations(
    conn: &mut SqliteConnection,
    app_state: &AppState,
) -> Result<(Vec<AgentConversation>, Vec<AgentConversationHistory>), diesel::result::Error> {
    use schema::agent_conversations::dsl::*;

    let records: Vec<AgentConversationRecord> = agent_conversations
        .select(AgentConversationRecord::as_select())
        .load(conn)?;
    let restore_ids = conversation_ids_for_startup(app_state, &records);
    let mut conversations_by_id: HashMap<String, (AgentConversation, Option<Vec<api::Task>>)> =
        records
            .into_iter()
            .map(|conversation| {
                let restored_tasks = restore_ids
                    .contains(&conversation.conversation_id)
                    .then(Vec::new);
                (
                    conversation.conversation_id.clone(),
                    (
                        AgentConversation {
                            conversation,
                            tasks: vec![],
                        },
                        restored_tasks,
                    ),
                )
            })
            .collect();

    // 一次只驻留一条 BLOB；未打开的历史跳过正文解码，更不会构造完整 AIConversation。
    let task_records = agent_tasks::table
        .select(AgentTaskRecord::as_select())
        .filter(diesel::dsl::sql::<diesel::sql_types::Bool>(&format!(
            "length(task) <= {MAX_TASK_BLOB_BYTES}"
        )))
        .load_iter::<AgentTaskRecord, DefaultLoadingMode>(conn)?;

    let mut invalid_conversation_ids = HashSet::new();
    for task_record in task_records {
        let task_record = task_record?;
        if let Some((conversation, restored_tasks)) =
            conversations_by_id.get_mut(&task_record.conversation_id)
        {
            let decoded = HistoryTask::decode(&task_record.task[..]).and_then(|history_task| {
                if let Some(tasks) = restored_tasks {
                    tasks.push(api::Task::decode(&task_record.task[..])?);
                }
                Ok(history_task.into_metadata_task())
            });
            match decoded {
                Ok(task) => conversation.tasks.push(task),
                Err(e) => {
                    log::error!("Failed to decode task protobuf: {e}");
                    invalid_conversation_ids.insert(task_record.conversation_id);
                }
            }
        }
    }
    conversations_by_id
        .retain(|conversation_key, _| !invalid_conversation_ids.contains(conversation_key));

    let mut restored = Vec::new();
    let mut histories = Vec::with_capacity(conversations_by_id.len());
    for (conversation, restored_tasks) in conversations_by_id.into_values() {
        if let Some(tasks) = restored_tasks {
            restored.push(AgentConversation {
                conversation: conversation.conversation.clone(),
                tasks,
            });
        }
        histories.push(AgentConversationHistory(conversation));
    }
    Ok((restored, histories))
}

fn conversation_ids_for_startup(
    app_state: &AppState,
    records: &[AgentConversationRecord],
) -> HashSet<String> {
    fn visit(node: &PaneNodeSnapshot, ids: &mut HashSet<String>) {
        match node {
            PaneNodeSnapshot::Branch(branch) => {
                for (_, child) in &branch.children {
                    visit(child, ids);
                }
            }
            PaneNodeSnapshot::Leaf(leaf) => {
                if let LeafContents::Terminal(terminal) = &leaf.contents {
                    ids.extend(
                        terminal
                            .conversation_ids_to_restore
                            .iter()
                            .map(ToString::to_string),
                    );
                    ids.extend(
                        terminal
                            .active_conversation_id
                            .iter()
                            .map(ToString::to_string),
                    );
                }
            }
        }
    }

    #[derive(serde::Deserialize, Default)]
    struct ConversationLink {
        parent_conversation_id: Option<String>,
    }

    let mut ids = HashSet::new();
    for window in &app_state.windows {
        for tab in &window.tabs {
            visit(&tab.root, &mut ids);
        }
    }
    let links: Vec<_> = records
        .iter()
        .map(|record| {
            let link = serde_json::from_str::<ConversationLink>(&record.conversation_data)
                .unwrap_or_default();
            (&record.conversation_id, link.parent_conversation_id)
        })
        .collect();
    // 子 agent 的 pane 不持久化，需沿父子关系补齐；双向闭包也覆盖直接打开子会话的情况。
    loop {
        let previous_len = ids.len();
        for (conversation_key, parent) in &links {
            if let Some(parent) = parent {
                if ids.contains(*conversation_key) || ids.contains(parent) {
                    ids.insert((*conversation_key).clone());
                    ids.insert(parent.clone());
                }
            }
        }
        if ids.len() == previous_len {
            return ids;
        }
    }
}

/// Read a single agent conversation by its ID, including decoded tasks.
pub(crate) fn read_agent_conversation_by_id(
    conn: &mut SqliteConnection,
    conversation_id_str: &str,
) -> Result<Option<AgentConversation>, diesel::result::Error> {
    use schema::agent_conversations::dsl as convo_dsl;
    use schema::agent_tasks::dsl as tasks_dsl;

    let maybe_record: Option<AgentConversationRecord> = convo_dsl::agent_conversations
        .filter(convo_dsl::conversation_id.eq(conversation_id_str.to_owned()))
        .select(AgentConversationRecord::as_select())
        .first(conn)
        .optional()?;

    let Some(conversation_record) = maybe_record else {
        return Ok(None);
    };

    let task_records: Vec<AgentTaskRecord> = schema::agent_tasks::table
        .filter(tasks_dsl::conversation_id.eq(conversation_id_str))
        .select(AgentTaskRecord::as_select())
        .load(conn)?;

    let mut decoded_tasks = Vec::new();
    for task_record in task_records.into_iter() {
        match api::Task::decode(&task_record.task[..]) {
            Ok(task) => decoded_tasks.push(task),
            Err(e) => {
                log::error!("Failed to decode task protobuf: {e}");
            }
        }
    }

    Ok(Some(AgentConversation {
        conversation: conversation_record,
        tasks: decoded_tasks,
    }))
}

pub(super) fn delete_agent_conversations(
    conn: &mut SqliteConnection,
    conversation_ids: Vec<String>,
) -> Result<(), diesel::result::Error> {
    use diesel::ExpressionMethods;
    use diesel::QueryDsl;
    use schema::agent_conversations::dsl::*;
    use schema::agent_tasks::dsl as tasks_dsl;

    conn.transaction::<_, Error, _>(|conn| {
        // Delete tasks for these conversations first (due to foreign key constraint)
        diesel::delete(
            agent_tasks::table.filter(tasks_dsl::conversation_id.eq_any(&conversation_ids)),
        )
        .execute(conn)?;

        // Delete the conversations themselves
        diesel::delete(
            agent_conversations::table().filter(conversation_id.eq_any(&conversation_ids)),
        )
        .execute(conn)?;

        Ok(())
    })?;

    Ok(())
}

#[cfg(test)]
#[path = "agent_tests.rs"]
mod tests;
