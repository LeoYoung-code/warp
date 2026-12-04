use super::*;

#[test]
fn cli_subagent_scroll_resumes_following_only_after_reaching_bottom() {
    let mut is_pinned = false;
    let content_height = 1600.;
    let viewport_height = 600.;

    for scroll_start in [200., 800., 998.] {
        let is_at_bottom =
            cli_subagent_conversation_is_at_bottom(scroll_start, content_height, viewport_height);
        assert!(!cli_subagent_update_conversation_scroll_pin_after_wheel(
            &mut is_pinned,
            -100.,
            scroll_start,
            Some(is_at_bottom),
        ));
        assert!(!is_pinned, "尚未到底时应保持历史阅读位置");
    }

    assert!(cli_subagent_update_conversation_scroll_pin_after_wheel(
        &mut is_pinned,
        -100.,
        1000.,
        Some(cli_subagent_conversation_is_at_bottom(
            1000.,
            content_height,
            viewport_height,
        )),
    ));
    assert!(is_pinned);
}

#[test]
fn cli_subagent_scroll_keeps_following_when_short_conversation_cannot_scroll() {
    let mut is_pinned = true;
    assert!(!cli_subagent_update_conversation_scroll_pin_after_wheel(
        &mut is_pinned,
        20.,
        0.,
        Some(cli_subagent_conversation_is_at_bottom(0., 250., 600.)),
    ));
    assert!(is_pinned);
}

#[test]
fn cli_subagent_scroll_ignores_horizontal_wheel_without_vertical_movement() {
    for initial_pin in [true, false] {
        let mut is_pinned = initial_pin;
        assert!(!cli_subagent_update_conversation_scroll_pin_after_wheel(
            &mut is_pinned,
            0.,
            400.,
            Some(false),
        ));
        assert_eq!(is_pinned, initial_pin);
    }
}

#[test]
fn cli_subagent_scroll_waits_for_layout_before_resuming_following() {
    let mut is_pinned = false;
    assert!(!cli_subagent_update_conversation_scroll_pin_after_wheel(
        &mut is_pinned,
        -200.,
        1000.,
        None,
    ));
    assert!(!is_pinned);
}

#[test]
fn cli_subagent_scroll_accounts_for_new_output_and_viewport_resize() {
    assert!(cli_subagent_conversation_is_at_bottom(1000., 1600., 600.));
    assert!(!cli_subagent_conversation_is_at_bottom(1000., 1700., 600.));
    assert!(!cli_subagent_conversation_is_at_bottom(1000., 1600., 500.));
    assert!(cli_subagent_conversation_is_at_bottom(1000., 1600., 700.));
}

#[test]
fn cli_subagent_scroll_tolerates_fractional_pixel_rounding_at_bottom() {
    assert!(cli_subagent_conversation_is_at_bottom(999.5, 1600., 600.));
    assert!(!cli_subagent_conversation_is_at_bottom(998., 1600., 600.));
}

#[test]
fn cli_subagent_scrollbar_track_click_leaves_bottom_without_snapping_back() {
    let mut is_pinned = true;
    assert!(cli_subagent_update_conversation_scroll_pin_after_pointer(
        &mut is_pinned,
        false,
        Some(false),
    ));
    assert!(!is_pinned);
}

#[test]
fn cli_subagent_scrollbar_drag_unpins_before_pointer_leaves_pane() {
    let mut is_pinned = true;
    assert!(cli_subagent_update_conversation_scroll_pin_after_pointer(
        &mut is_pinned,
        true,
        Some(true),
    ));
    assert!(!is_pinned);
    assert!(!cli_subagent_update_conversation_scroll_pin_after_pointer(
        &mut is_pinned,
        true,
        Some(true),
    ));
    assert!(!is_pinned, "拖动期间即使仍在底部也不重新锁定滚动");
}

#[test]
fn cli_subagent_scrollbar_release_at_bottom_resumes_following() {
    let mut is_pinned = false;
    assert!(cli_subagent_update_conversation_scroll_pin_after_pointer(
        &mut is_pinned,
        false,
        Some(true),
    ));
    assert!(is_pinned);
}
