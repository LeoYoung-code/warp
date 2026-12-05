use super::*;
use crate::test_util::terminal::{
    add_window_with_id_and_terminal, initialize_app_for_terminal_view,
};
use warpui::{App, SingletonEntity as _};

fn with_alt_screen(test: impl FnOnce(&mut AltScreenElement) + 'static) {
    App::test((), |mut app| async move {
        initialize_app_for_terminal_view(&mut app);
        let (_, terminal) = add_window_with_id_and_terminal(&mut app, None);
        terminal.read(&app, |view, ctx| {
            let render_context = {
                let model = view.model.lock();
                view.get_terminal_view_render_context(&model, ctx)
            };
            let mut element = AltScreenElement::new(
                view.model.clone(),
                render_context,
                view.find_model().clone(),
                EnforceMinimumContrast::default(),
                None,
                Appearance::as_ref(ctx),
                Lines::zero(),
                None,
                None,
            );
            test(&mut element);
        });
    });
}

#[cfg(target_os = "macos")]
#[test]
fn tui_file_links_require_cmd_without_changing_plain_mouse_reporting() {
    with_alt_screen(|element| {
        element.model.lock().process_bytes("\x1b[?1049h\x1b[?1006h");
        assert_eq!(element.hover_editor_state(false), TerminalEditor::Yes);
        assert_eq!(element.hover_editor_state(true), TerminalEditor::No);
        assert_eq!(element.hover_editor_state(false), TerminalEditor::Yes);
        element.model.lock().process_bytes("\x1b[?1006l");
        assert_eq!(element.hover_editor_state(false), TerminalEditor::No);
    });
}

#[test]
fn direct_link_click_is_not_forwarded_but_other_clicks_are_preserved() {
    with_alt_screen(|element| {
        let point = Point::new(0, 3);
        element.highlighted_url = Some(Link {
            range: Point::new(0, 2)..=Point::new(0, 5),
            is_empty: false,
        });
        let modifiers = ModifiersState {
            cmd: true,
            ctrl: true,
            ..Default::default()
        };
        for action in [MouseAction::Pressed, MouseAction::Released] {
            let mouse = MouseState::new(MouseButton::Left, action, modifiers);
            assert!(element.opens_link_directly(&mouse, point));
            assert!(!element.opens_link_directly(&mouse, Point::new(0, 6)));
            let plain = MouseState::new(MouseButton::Left, action, Default::default());
            assert!(!element.opens_link_directly(&plain, point));
        }
        element.highlighted_url = None;
        let mouse = MouseState::new(MouseButton::Left, MouseAction::Pressed, modifiers);
        assert!(!element.opens_link_directly(&mouse, point));
    });
}
