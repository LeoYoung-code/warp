use super::{cancel_native_completion_request, NativeShellCompletionsState, PtyWrite};
use crate::terminal::model::completions::ShellCompletion;
use std::collections::VecDeque;

fn waiting_for_prompt(
    results_tx: async_channel::Sender<Vec<ShellCompletion>>,
) -> NativeShellCompletionsState {
    NativeShellCompletionsState::AwaitingPrompt {
        buffer_text: "git ".to_owned(),
        results_tx,
    }
}

#[test]
fn receiver_drop_releases_missing_prompt_and_preserves_user_command_order() {
    let (sender, receiver) = async_channel::unbounded();
    let mut in_flight = Some(waiting_for_prompt(sender.clone()));
    let mut writes = VecDeque::from([
        PtyWrite::Bytes {
            bytes: b"first\r"[..].into(),
        },
        PtyWrite::Bytes {
            bytes: b"second\r"[..].into(),
        },
    ]);
    assert!(in_flight
        .as_ref()
        .is_some_and(|state| state.is_awaiting_prompt()));
    drop(receiver);
    warpui::r#async::block_on(sender.closed());
    assert!(cancel_native_completion_request(
        &mut writes,
        &mut in_flight,
        &sender
    ));
    assert!(in_flight.is_none());
    for expected in [b"first\r".as_slice(), b"second\r".as_slice()] {
        assert!(
            matches!(writes.pop_front(), Some(PtyWrite::Bytes { bytes }) if &bytes[..] == expected)
        );
    }
    assert!(writes.is_empty());
}

#[test]
fn cancelled_queued_completion_does_not_remove_commands_or_other_request() {
    let (sender, _receiver) = async_channel::unbounded();
    let (other_sender, _other_receiver) = async_channel::unbounded();
    let mut in_flight = None;
    let mut writes = VecDeque::from([
        PtyWrite::Bytes {
            bytes: b"first\r"[..].into(),
        },
        PtyWrite::RunNativeShellCompletions(waiting_for_prompt(sender.clone())),
        PtyWrite::RunNativeShellCompletions(waiting_for_prompt(other_sender.clone())),
        PtyWrite::Bytes {
            bytes: b"second\r"[..].into(),
        },
    ]);
    assert!(!cancel_native_completion_request(
        &mut writes,
        &mut in_flight,
        &sender
    ));
    assert_eq!(writes.len(), 3);
    assert!(
        matches!(writes.pop_front(), Some(PtyWrite::Bytes { bytes }) if &bytes[..] == b"first\r")
    );
    assert!(
        matches!(writes.pop_front(), Some(PtyWrite::RunNativeShellCompletions(state)) if state.results_sender().same_channel(&other_sender))
    );
    assert!(
        matches!(writes.pop_front(), Some(PtyWrite::Bytes { bytes }) if &bytes[..] == b"second\r")
    );
}

#[test]
fn stale_cancellation_does_not_clear_new_in_flight_completion() {
    let (old_sender, _old_receiver) = async_channel::unbounded();
    let (new_sender, _new_receiver) = async_channel::unbounded();
    let mut in_flight = Some(waiting_for_prompt(new_sender.clone()));
    assert!(!cancel_native_completion_request(
        &mut VecDeque::new(),
        &mut in_flight,
        &old_sender
    ));
    assert!(in_flight
        .as_ref()
        .is_some_and(|state| state.results_sender().same_channel(&new_sender)));
}

#[test]
fn completed_request_receiver_drop_does_not_interrupt_shell() {
    let (sender, receiver) = async_channel::unbounded();
    let mut in_flight = None;
    drop(receiver);
    warpui::r#async::block_on(sender.closed());
    assert!(!cancel_native_completion_request(
        &mut VecDeque::new(),
        &mut in_flight,
        &sender
    ));
}

#[test]
fn cancelling_result_wait_does_not_interrupt_a_later_user_command() {
    let (sender, _receiver) = async_channel::unbounded();
    let mut in_flight = Some(NativeShellCompletionsState::AwaitingResults {
        results_tx: sender.clone(),
    });
    assert!(!cancel_native_completion_request(
        &mut VecDeque::new(),
        &mut in_flight,
        &sender
    ));
    assert!(in_flight.is_none());
}
