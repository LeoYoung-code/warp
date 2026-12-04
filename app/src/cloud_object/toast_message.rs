use warpui::AppContext;

use crate::cloud_object::update_manager::{InitiatedBy, ObjectOperation, OperationSuccessType};

use super::{GenericStringObjectFormat, JsonObjectType, ObjectType, StoredObject};

pub struct StoredObjectToastMessage;

impl StoredObjectToastMessage {
    pub fn toast_message(
        object: &dyn StoredObject,
        operation: &ObjectOperation,
        success_type: &OperationSuccessType,
        app: &AppContext,
    ) -> Option<String> {
        let object_name = match object.model_type_name() {
            "Workflow" => crate::t!("drive-workflow"),
            "Prompt" => crate::t!("drive-prompt"),
            "Notebook" => crate::t!("drive-notebook"),
            "Plan" => crate::t!("vertical-tabs-pane-kind-plan"),
            "Folder" => crate::t!("drive-folder"),
            "Environment variables" => crate::t!("drive-environment-variables"),
            "Rule" => crate::t!("common-rule"),
            name => name.to_owned(),
        };
        let object_name_lowercase = object_name.to_ascii_lowercase();

        match (object.object_type(), operation, success_type) {
            // We should only show toasts for creates initiated by the user, not by the system
            (_, ObjectOperation::Create { initiated_by: InitiatedBy::User }, OperationSuccessType::Success) => {
                let containing_object_name = object.containing_object_name(app);
                Some(crate::t!("app-ui-object-name-saved-to-containing-object-name", object_name = object_name.as_str(), containing_object_name = containing_object_name.as_str()))
            }
            // notebooks intentionally do not have an update message, as they are updated
            // as the user types and so toasts would be VERY noisy
            (
                ObjectType::Notebook,
                ObjectOperation::Update,
                OperationSuccessType::Success,
            ) => None,
            (_, ObjectOperation::Update, OperationSuccessType::Success) => {
                Some(crate::t!("app-ui-object-name-updated", object_name = object_name.as_str()))
            }
            (_, ObjectOperation::MoveToFolder, OperationSuccessType::Success) | (_, ObjectOperation::MoveToDrive, OperationSuccessType::Success) => {
                let containing_object_name = object.containing_object_name(app);
                Some(crate::t!("app-ui-object-name-moved-to-containing-object-name", object_name = object_name.as_str(), containing_object_name = containing_object_name.as_str()))
            }
            (_, ObjectOperation::Trash, OperationSuccessType::Success) => {
                Some(crate::t!("app-ui-object-name-trashed", object_name = object_name.as_str()))
            }
            (_, ObjectOperation::Untrash, OperationSuccessType::Success) => {
                Some(crate::t!("app-ui-object-name-restored", object_name = object_name.as_str()))
            }
            (_, ObjectOperation::Leave, OperationSuccessType::Success) => {
                Some(crate::t!("app-ui-left-object-name", object_name = object_name.as_str()))
            }
            (_, ObjectOperation::Create { initiated_by: InitiatedBy::User }, OperationSuccessType::Failure) => {
                Some(crate::t!("app-ui-failed-to-create-object-name", object_name = object_name_lowercase.as_str()))
            }
            (_, ObjectOperation::Create { initiated_by: InitiatedBy::User }, OperationSuccessType::Denied(message)) => {
                Some(message.to_string())
            }
            (_, ObjectOperation::Update, OperationSuccessType::Failure) => {
                Some(crate::t!("app-ui-failed-to-update-object-name", object_name = object_name_lowercase.as_str()))
            }
            (_, ObjectOperation::MoveToFolder, OperationSuccessType::Failure) | (_, ObjectOperation::MoveToDrive, OperationSuccessType::Failure) => {
                Some(crate::t!("app-ui-failed-to-move-object-name", object_name = object_name_lowercase.as_str()))
            }
            (_, ObjectOperation::Trash, OperationSuccessType::Failure) => {
                Some(crate::t!("app-ui-failed-to-trash-object-name", object_name = object_name_lowercase.as_str()))
            }
            (_, ObjectOperation::Untrash, OperationSuccessType::Failure) => {
                Some(crate::t!("app-ui-failed-to-restore-object-name", object_name = object_name_lowercase.as_str()))
            }
            // We should only show deletion failure toasts for user-initiated deletions.
            (_, ObjectOperation::Delete { initiated_by: InitiatedBy::User }, OperationSuccessType::Failure) => {
                Some(crate::t!("app-ui-failed-to-delete-object-name", object_name = object_name_lowercase.as_str()))
            }
            (_, ObjectOperation::Leave, OperationSuccessType::Failure) => {
                Some(crate::t!("app-ui-failed-to-leave-object-name", object_name = object_name.as_str()))
            }
            (
                ObjectType::Workflow,
                ObjectOperation::Update,
                OperationSuccessType::Rejection,
            ) => {
                Some(crate::t!("app-ui-this-workflow-could-not-be-saved-because-changes-were-made-while-you-were-ed").to_string())
            }
            (
                ObjectType::GenericStringObject(GenericStringObjectFormat::Json(JsonObjectType::EnvVarCollection)),
                ObjectOperation::Update,
                OperationSuccessType::Rejection,
            ) => {
                Some(crate::t!("app-ui-environment-variables-could-not-be-saved-because-changes-were-made-while-you").to_string())
            }
            (
                ObjectType::GenericStringObject(GenericStringObjectFormat::Json(JsonObjectType::AIFact)),
                ObjectOperation::Update,
                OperationSuccessType::Rejection,
            ) => {
                Some(crate::t!("app-ui-rule-could-not-be-saved-because-changes-were-made-while-you-were-editing").to_string())
            }
            (_, ObjectOperation::TakeEditAccess, OperationSuccessType::Failure) => {
                Some(crate::t!("app-ui-failed-to-start-editing-object-name", object_name = object_name_lowercase.as_str()))
            }
            _ => None,
        }
    }

    pub fn toast_deletion_confirm_message(
        num_objects: i32,
        operation: &ObjectOperation,
        success_type: &OperationSuccessType,
    ) -> Option<String> {
        let count_objects_message = crate::t!("app-ui-object-count", count = num_objects);
        match (operation, success_type) {
            // We should only show deletion failure toasts for user-initiated deletions.
            (
                ObjectOperation::Delete {
                    initiated_by: InitiatedBy::User,
                },
                OperationSuccessType::Success,
            ) => Some(crate::t!(
                "app-ui-objects-deleted-forever",
                objects = count_objects_message.as_str()
            )),
            (ObjectOperation::EmptyTrash, OperationSuccessType::Success) => Some(crate::t!(
                "app-ui-trash-emptied-objects-deleted-forever",
                objects = count_objects_message.as_str()
            )),
            (ObjectOperation::EmptyTrash, OperationSuccessType::Failure) => {
                Some(crate::t!("app-ui-failed-to-empty-trash").to_string())
            }
            (ObjectOperation::EmptyTrash, OperationSuccessType::Rejection) => {
                Some(crate::t!("app-ui-no-objects-in-trash-to-empty").to_string())
            }
            _ => None,
        }
    }
}
