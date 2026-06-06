use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::app::{App, Mode};

pub fn handle_key(app: &mut App, key: KeyEvent) -> bool {
    if is_emergency_quit(key) {
        return true;
    }

    if is_global_engine_toggle(key) {
        app.toggle_global_engine();
        return false;
    }

    if app.mode == Mode::Action {
        return handle_action_mode(app, key);
    }

    match key.code {
        KeyCode::Tab => {
            app.mode = Mode::Action;
            false
        }
        KeyCode::Esc => {
            app.clear_or_go_up();
            false
        }
        KeyCode::Backspace | KeyCode::Delete => {
            app.pop_query_char();
            false
        }
        KeyCode::Up => {
            app.move_up();
            false
        }
        KeyCode::Down => {
            app.move_down();
            false
        }
        KeyCode::Enter => {
            app.enter_selected();
            false
        }
        KeyCode::Char(value) => {
            if key.modifiers.is_empty() || key.modifiers == KeyModifiers::SHIFT {
                app.push_query_char(value);
            }
            false
        }
        _ => false,
    }
}

fn handle_action_mode(app: &mut App, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Esc | KeyCode::Tab => app.mode = Mode::Browse,
        KeyCode::Char('c') => app.action_cd_selected(),
        KeyCode::Char('f') => app.toggle_search_scope(),
        KeyCode::Char('o') => app.action_open_selected(),
        KeyCode::Char('p') => app.action_copy_selected(),
        KeyCode::Char('r') => app.rebuild_global_index(),
        KeyCode::Char('s') => app.action_reveal_selected(),
        KeyCode::Char('q') => return true,
        _ => app.mode = Mode::Browse,
    }

    false
}

fn is_emergency_quit(key: KeyEvent) -> bool {
    matches!(
        key.code,
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL)
    )
}

fn is_global_engine_toggle(key: KeyEvent) -> bool {
    matches!(
        key.code,
        KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::ALT)
    )
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use super::handle_key;
    use crate::app::{App, ExitAction, Mode, SearchScope};

    #[test]
    fn ctrl_c_quits_from_browse_mode_with_active_query() {
        let mut app = test_app();
        app.query = "notes".to_string();

        let should_quit = handle_key(&mut app, ctrl_c());

        assert!(should_quit);
        assert!(app.exit_action.is_none());
    }

    #[test]
    fn ctrl_c_quits_from_action_mode_before_plain_c_handler() {
        let mut app = test_app();
        app.mode = Mode::Action;

        let should_quit = handle_key(&mut app, ctrl_c());

        assert!(should_quit);
        assert!(app.exit_action.is_none());
    }

    #[test]
    fn ctrl_c_quits_from_global_browse_mode() {
        let mut app = test_app();
        press_tab_then_f(&mut app);

        let should_quit = handle_key(&mut app, ctrl_c());

        assert!(should_quit);
        assert_eq!(app.search_scope, SearchScope::Global);
        assert!(app.exit_action.is_none());
    }

    #[test]
    fn plain_q_updates_search_in_browse_mode_instead_of_quitting() {
        let mut app = test_app();

        let should_quit = handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('q'), KeyModifiers::empty()),
        );

        assert!(!should_quit);
        assert_eq!(app.query, "q");
        assert_eq!(app.mode, Mode::Browse);
        assert!(app.exit_action.is_none());
    }

    #[test]
    fn plain_q_quits_in_action_mode() {
        let mut app = test_app();
        app.mode = Mode::Action;

        let should_quit = handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('q'), KeyModifiers::empty()),
        );

        assert!(should_quit);
        assert!(app.exit_action.is_none());
    }

    #[test]
    fn plain_c_still_runs_cd_action_in_action_mode() {
        let mut app = test_app();
        app.mode = Mode::Action;

        let should_quit = handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::empty()),
        );

        assert!(!should_quit);
        assert!(
            matches!(app.exit_action, Some(ExitAction::Emit(ref value)) if value.starts_with("cd:"))
        );
    }

    #[test]
    fn tab_then_f_toggles_to_global_and_exits_action_mode() {
        let mut app = test_app();

        let should_quit = handle_key(&mut app, KeyEvent::new(KeyCode::Tab, KeyModifiers::empty()));
        assert!(!should_quit);
        assert_eq!(app.mode, Mode::Action);

        let should_quit = handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('f'), KeyModifiers::empty()),
        );

        assert!(!should_quit);
        assert_eq!(app.mode, Mode::Browse);
        assert_eq!(app.search_scope, SearchScope::Global);
        assert!(app.is_global_scan_in_progress());
        assert_eq!(app.search_prompt(), "Search global:");
        assert!(app.status_line().contains("engine: wayfinder index"));
    }

    #[test]
    fn tab_then_f_again_toggles_back_to_local() {
        let mut app = test_app();

        press_tab_then_f(&mut app);
        assert_eq!(app.search_scope, SearchScope::Global);

        let should_quit = handle_key(&mut app, KeyEvent::new(KeyCode::Tab, KeyModifiers::empty()));
        assert!(!should_quit);
        assert_eq!(app.mode, Mode::Action);

        let should_quit = handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('f'), KeyModifiers::empty()),
        );

        assert!(!should_quit);
        assert_eq!(app.mode, Mode::Browse);
        assert_eq!(app.search_scope, SearchScope::Local);
        assert_eq!(app.search_prompt(), "Search local:");
    }

    #[test]
    fn tab_then_r_starts_rebuild_in_global_scope() {
        let mut app = cached_global_app();

        press_tab_then_f(&mut app);
        assert_eq!(app.search_scope, SearchScope::Global);
        assert!(!app.is_global_scan_in_progress());
        assert!(app.status_line().contains("cache loaded"));

        let should_quit = handle_key(&mut app, KeyEvent::new(KeyCode::Tab, KeyModifiers::empty()));
        assert!(!should_quit);
        assert_eq!(app.mode, Mode::Action);

        let should_quit = handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('r'), KeyModifiers::empty()),
        );

        assert!(!should_quit);
        assert_eq!(app.mode, Mode::Browse);
        assert_eq!(app.search_scope, SearchScope::Global);
        assert!(app.is_global_scan_in_progress());
        assert!(app.status_line().contains("rebuilding…"));
    }

    #[test]
    fn alt_r_toggles_global_engine() {
        let mut app = cached_global_app();

        press_tab_then_f(&mut app);
        assert!(app.status_line().contains("engine: wayfinder index"));

        let should_quit = handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT),
        );

        assert!(!should_quit);
        assert!(app.status_line().contains("engine: spotlight"));

        let should_quit = handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('r'), KeyModifiers::ALT),
        );

        assert!(!should_quit);
        assert!(app.status_line().contains("engine: wayfinder index"));
    }

    #[test]
    fn backspace_with_non_empty_query_removes_a_character() {
        let mut app = test_app();
        app.query = "notes".to_string();

        let should_quit = handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Backspace, KeyModifiers::empty()),
        );

        assert!(!should_quit);
        assert_eq!(app.query, "note");
    }

    #[test]
    fn backspace_with_empty_query_does_not_go_up_a_folder() {
        let mut app = nested_test_app();
        let original_path = app.current_path.clone();

        let should_quit = handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Backspace, KeyModifiers::empty()),
        );

        assert!(!should_quit);
        assert_eq!(app.current_path, original_path);
        assert!(app.query.is_empty());
    }

    #[test]
    fn delete_with_empty_query_does_not_go_up_a_folder() {
        let mut app = nested_test_app();
        let original_path = app.current_path.clone();

        let should_quit = handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Delete, KeyModifiers::empty()),
        );

        assert!(!should_quit);
        assert_eq!(app.current_path, original_path);
        assert!(app.query.is_empty());
    }

    #[test]
    fn esc_with_empty_local_query_still_goes_up_a_folder() {
        let mut app = nested_test_app();
        let original_path = app.current_path.clone();

        let should_quit = handle_key(&mut app, KeyEvent::new(KeyCode::Esc, KeyModifiers::empty()));

        assert!(!should_quit);
        assert_ne!(app.current_path, original_path);
        assert_eq!(
            app.current_path,
            original_path.parent().expect("parent path")
        );
    }

    #[test]
    fn action_footer_includes_rebuild_and_has_no_trailing_separator() {
        let app = test_app();
        let footer = app.action_footer_line();

        assert!(footer.contains("r rebuild index"));
        assert!(footer.contains("Option+r engine"));
        assert!(!footer.ends_with("·"));
    }

    #[test]
    fn normal_footer_does_not_duplicate_scope() {
        let app = test_app();
        let footer = app.browse_footer_line();

        assert!(!footer.contains("scope"));
        assert!(!footer.contains("local search filters"));
        assert!(!footer.contains("global search scans"));
        assert!(!footer.ends_with("·"));
    }

    fn ctrl_c() -> KeyEvent {
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)
    }

    fn test_app() -> App {
        let root = temp_fixture_dir("workspace");
        fs::create_dir_all(root.join("docs")).expect("create docs dir");
        fs::write(root.join("notes.txt"), "hello").expect("create file");

        let global_root = temp_fixture_dir("global-root");
        fs::create_dir_all(global_root.join("Archives")).expect("create archives dir");
        fs::write(global_root.join("disk-image.dmg"), "hello").expect("create global file");
        let global_index_path = temp_fixture_dir("global-index").join("global_index.json");

        App::new_for_test(root, vec![global_root], global_index_path).expect("create app")
    }

    fn cached_global_app() -> App {
        let root = temp_fixture_dir("cached-workspace");
        fs::create_dir_all(root.join("docs")).expect("create cached docs dir");

        let global_root = temp_fixture_dir("cached-global-root");
        fs::create_dir_all(global_root.join("Archives")).expect("create cached archives dir");
        fs::write(global_root.join("disk-image.dmg"), "hello").expect("create cached global file");

        let cache_dir = temp_fixture_dir("cached-global-index");
        let global_index_path = cache_dir.join("global_index.json");
        let cached_candidates = vec![crate::fs::FileItem {
            name: "disk-image.dmg".to_string(),
            path: global_root.join("disk-image.dmg"),
            is_dir: false,
            search_name: "disk-image.dmg".to_string(),
        }];
        crate::global_search::save_index(
            &global_index_path,
            std::slice::from_ref(&global_root),
            &cached_candidates,
        )
        .expect("save cached global index");

        App::new_for_test(root, vec![global_root], global_index_path).expect("create cached app")
    }

    fn nested_test_app() -> App {
        let root = temp_fixture_dir("nested-workspace");
        let child = root.join("child");
        fs::create_dir_all(child.join("docs")).expect("create nested docs dir");
        fs::write(child.join("notes.txt"), "hello").expect("create nested file");

        let global_root = temp_fixture_dir("nested-global-root");
        fs::create_dir_all(global_root.join("Archives")).expect("create nested archives dir");
        let global_index_path = temp_fixture_dir("nested-global-index").join("global_index.json");

        App::new_for_test(child, vec![global_root], global_index_path).expect("create nested app")
    }

    fn press_tab_then_f(app: &mut App) {
        let should_quit = handle_key(app, KeyEvent::new(KeyCode::Tab, KeyModifiers::empty()));
        assert!(!should_quit);
        let should_quit = handle_key(
            app,
            KeyEvent::new(KeyCode::Char('f'), KeyModifiers::empty()),
        );
        assert!(!should_quit);
    }

    fn temp_fixture_dir(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time before unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("wayfinder-input-test-{label}-{unique}"));
        if path.exists() {
            fs::remove_dir_all(&path).expect("remove existing temp dir");
        }
        fs::create_dir_all(&path).expect("create temp dir");
        path
    }
}
