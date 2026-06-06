use std::{env, io, path::Path, path::PathBuf};

use crate::{
    fs::{FileItem, RecursiveSearchScanner, list_directory, resolve_start_path, sort_items},
    global_search::{self, GlobalIndexStatus, GlobalSearchEngine},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Browse,
    Action,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchScope {
    Local,
    Global,
}

#[derive(Debug)]
pub enum ExitAction {
    Emit(String),
    OpenFile(PathBuf),
    RevealInFinder(PathBuf),
}

#[derive(Clone, Debug)]
pub struct RowDisplay {
    pub icon: &'static str,
    pub name: String,
    pub path: Option<String>,
}

#[derive(Debug)]
pub struct App {
    pub current_path: PathBuf,
    pub query: String,
    pub items: Vec<FileItem>,
    pub filtered_indices: Vec<usize>,
    pub selected: usize,
    pub folder_count: usize,
    pub mode: Mode,
    pub search_scope: SearchScope,
    pub exit_action: Option<ExitAction>,
    pub error: Option<String>,
    local_items: Vec<FileItem>,
    local_query: String,
    configured_global_roots: Option<Vec<PathBuf>>,
    configured_global_index_path: Option<PathBuf>,
    global_candidates: Vec<FileItem>,
    global_engine: GlobalSearchEngine,
    global_scan: Option<RecursiveSearchScanner>,
    global_index_status: GlobalIndexStatus,
    global_roots: Vec<PathBuf>,
}

impl App {
    pub fn new(start_path: PathBuf) -> io::Result<Self> {
        Self::new_with_configured_global_settings(start_path, None, None)
    }

    #[cfg(test)]
    pub(crate) fn new_for_test(
        start_path: PathBuf,
        global_roots: Vec<PathBuf>,
        global_index_path: PathBuf,
    ) -> io::Result<Self> {
        Self::new_with_configured_global_settings(
            start_path,
            Some(global_roots),
            Some(global_index_path),
        )
    }

    fn new_with_configured_global_settings(
        start_path: PathBuf,
        configured_global_roots: Option<Vec<PathBuf>>,
        configured_global_index_path: Option<PathBuf>,
    ) -> io::Result<Self> {
        let current_path = resolve_start_path(start_path)?;
        let items = list_directory(&current_path)?;
        let mut app = Self {
            current_path,
            query: String::new(),
            local_query: String::new(),
            items: items.clone(),
            local_items: items,
            filtered_indices: Vec::new(),
            configured_global_roots,
            configured_global_index_path,
            global_candidates: Vec::new(),
            global_engine: GlobalSearchEngine::WayfinderIndex,
            global_scan: None,
            global_index_status: GlobalIndexStatus::Ready,
            global_roots: Vec::new(),
            selected: 0,
            folder_count: 0,
            mode: Mode::Browse,
            search_scope: SearchScope::Local,
            exit_action: None,
            error: None,
        };
        app.apply_filter();
        Ok(app)
    }

    pub fn apply_filter(&mut self) {
        self.folder_count = self.items.iter().filter(|item| item.is_dir).count();

        match self.search_scope {
            SearchScope::Local => self.apply_local_filter(),
            SearchScope::Global => self.apply_global_filter(),
        }

        if self.filtered_indices.is_empty() {
            self.selected = 0;
        } else if self.selected >= self.filtered_indices.len() {
            self.selected = self.filtered_indices.len() - 1;
        }
    }

    pub fn selected_item(&self) -> Option<&FileItem> {
        self.filtered_indices
            .get(self.selected)
            .and_then(|index| self.items.get(*index))
    }

    pub fn visible_item_count(&self) -> usize {
        self.filtered_indices.len()
    }

    pub fn visible_items(&self) -> impl Iterator<Item = (usize, &FileItem)> {
        self.filtered_indices
            .iter()
            .enumerate()
            .filter_map(|(visible_index, item_index)| {
                self.items
                    .get(*item_index)
                    .map(|item| (visible_index, item))
            })
    }

    pub fn change_directory(&mut self, path: PathBuf) {
        match list_directory(&path) {
            Ok(items) => {
                self.current_path = path;
                self.query.clear();
                self.local_query.clear();
                self.items = items.clone();
                self.local_items = items;
                self.selected = 0;
                self.error = None;
                self.mode = Mode::Browse;
                self.search_scope = SearchScope::Local;
                self.apply_filter();
            }
            Err(error) => {
                self.error = Some(error.to_string());
            }
        }
    }

    pub fn go_up(&mut self) {
        if self.search_scope == SearchScope::Global {
            self.switch_to_local();
            return;
        }

        if let Some(parent) = self.current_path.parent()
            && parent != self.current_path
        {
            self.change_directory(parent.to_path_buf());
        }
    }

    pub fn enter_selected(&mut self) {
        let Some(selected_item) = self.selected_item() else {
            return;
        };

        let selected_path = selected_item.path.clone();
        if selected_item.is_dir {
            if self.search_scope == SearchScope::Global {
                self.mode = Mode::Browse;
                self.change_directory(selected_path);
            } else {
                self.change_directory(selected_path);
            }
        } else {
            self.exit_action = Some(ExitAction::OpenFile(selected_path));
        }
    }

    pub fn action_cd_selected(&mut self) {
        let target = self
            .selected_item()
            .map(|item| {
                if item.is_dir {
                    item.path.clone()
                } else {
                    item.path
                        .parent()
                        .unwrap_or(self.current_path.as_path())
                        .to_path_buf()
                }
            })
            .unwrap_or_else(|| self.current_path.clone());
        self.action_result("cd", target);
    }

    pub fn action_open_selected(&mut self) {
        let target = self.selected_path_or_current();
        self.action_result("open", target);
    }

    pub fn action_copy_selected(&mut self) {
        let target = self.selected_path_or_current();
        self.action_result("copy", target);
    }

    pub fn action_reveal_selected(&mut self) {
        let target = self.selected_path_or_current();
        self.exit_action = Some(ExitAction::RevealInFinder(target));
    }

    pub fn toggle_search_scope(&mut self) {
        match self.search_scope {
            SearchScope::Local => self.switch_to_global(),
            SearchScope::Global => self.switch_to_local(),
        }
        self.mode = Mode::Browse;
    }

    pub fn toggle_global_engine(&mut self) {
        self.global_engine = self.global_engine.toggle();
        self.mode = Mode::Browse;

        if self.search_scope == SearchScope::Global {
            self.refresh_global_source();
            self.apply_filter();
        }
    }

    pub fn rebuild_global_index(&mut self) {
        self.mode = Mode::Browse;
        if self.search_scope != SearchScope::Global {
            return;
        }

        self.global_engine = GlobalSearchEngine::WayfinderIndex;
        let roots = self.resolved_global_roots();
        self.start_global_index_build(roots, GlobalIndexStatus::Rebuilding);
        self.error = None;
        self.apply_filter();
    }

    pub fn move_up(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }

    pub fn move_down(&mut self) {
        if self.selected + 1 < self.filtered_indices.len() {
            self.selected += 1;
        }
    }

    pub fn push_query_char(&mut self, value: char) {
        self.query.push(value);
        self.selected = 0;
        self.apply_filter();
    }

    pub fn pop_query_char(&mut self) {
        if self.query.pop().is_some() {
            self.selected = 0;
            self.apply_filter();
        }
    }

    pub fn clear_or_go_up(&mut self) {
        if self.search_scope == SearchScope::Global {
            self.switch_to_local();
            return;
        }

        if self.query.is_empty() {
            self.go_up();
        } else {
            self.query.clear();
            self.selected = 0;
            self.apply_filter();
        }
    }

    pub fn action_result(&mut self, action: &str, target: PathBuf) {
        self.exit_action = Some(ExitAction::Emit(format!("{}:{}", action, target.display())));
    }

    pub fn display_path(&self, max_width: usize) -> String {
        let raw = match self.search_scope {
            SearchScope::Local => self.current_path.display().to_string(),
            SearchScope::Global => {
                let label = global_search::roots_label(&self.global_roots);
                format!("roots: {}", label)
            }
        };

        shorten_display_path(raw, max_width)
    }

    pub fn title_label(&self, max_width: usize) -> String {
        match self.search_scope {
            SearchScope::Local => self.display_path(max_width),
            SearchScope::Global => "Global search".to_string(),
        }
    }

    pub fn scope_label(&self) -> &'static str {
        match self.search_scope {
            SearchScope::Local => "local",
            SearchScope::Global => "global",
        }
    }

    pub fn search_prompt(&self) -> &'static str {
        match self.search_scope {
            SearchScope::Local => "Search local:",
            SearchScope::Global => "Search global:",
        }
    }

    pub fn search_placeholder(&self) -> &'static str {
        match self.search_scope {
            SearchScope::Local => "type to filter…",
            SearchScope::Global => "type to search global roots…",
        }
    }

    pub fn browse_footer_line(&self) -> &'static str {
        "type search · ↑↓ move · Enter open/jump · Tab actions"
    }

    pub fn action_footer_line(&self) -> &'static str {
        "action mode · c cd · o open · p copy path · s show in Finder · f search scope · r rebuild index · Option+r engine · q quit · Esc cancel"
    }

    pub fn footer_text(&self) -> &'static str {
        match self.mode {
            Mode::Browse => self.browse_footer_line(),
            Mode::Action => self.action_footer_line(),
        }
    }

    pub fn status_line(&self) -> String {
        match self.search_scope {
            SearchScope::Local => format!(
                "scope: {} · {} folders · {} files · {} visible",
                self.scope_label(),
                self.folder_count,
                self.items.len().saturating_sub(self.folder_count),
                self.visible_item_count()
            ),
            SearchScope::Global => match self.global_engine {
                GlobalSearchEngine::WayfinderIndex => format!(
                    "scope: {} · engine: {} · {} · {} candidates · {} visible",
                    self.scope_label(),
                    self.global_engine.label(),
                    self.global_index_status.label(),
                    self.items.len(),
                    self.visible_item_count()
                ),
                GlobalSearchEngine::Spotlight => format!(
                    "scope: {} · engine: {} · {} visible",
                    self.scope_label(),
                    self.global_engine.label(),
                    self.visible_item_count()
                ),
            },
        }
    }

    pub fn advance_global_search_scan(&mut self, max_entries: usize) {
        let Some(scanner) = self.global_scan.as_mut() else {
            return;
        };

        scanner.scan_batch(&mut self.global_candidates, max_entries);
        if scanner.is_finished() {
            sort_items(&mut self.global_candidates);
            self.global_scan = None;
            self.global_index_status = GlobalIndexStatus::Ready;

            if let Some(cache_path) = self.resolved_global_index_path()
                && let Err(error) = global_search::save_index(
                    &cache_path,
                    &self.global_roots,
                    &self.global_candidates,
                )
            {
                self.error = Some(format!("global index cache save failed: {error}"));
            }
        }

        if self.search_scope == SearchScope::Global {
            self.items.clone_from(&self.global_candidates);
            self.apply_filter();
        }
    }

    pub fn is_global_scan_in_progress(&self) -> bool {
        self.search_scope == SearchScope::Global
            && self.global_engine == GlobalSearchEngine::WayfinderIndex
            && self.global_scan.is_some()
    }

    pub fn row_display(&self, item: &FileItem, max_width: usize) -> RowDisplay {
        match self.search_scope {
            SearchScope::Local => RowDisplay {
                icon: icon_for(item.is_dir),
                name: truncate_text(
                    &format!(
                        "{}{}",
                        item.name,
                        if item.is_dir {
                            std::path::MAIN_SEPARATOR.to_string()
                        } else {
                            String::new()
                        }
                    ),
                    max_width,
                ),
                path: None,
            },
            SearchScope::Global => {
                if max_width < 16 {
                    return RowDisplay {
                        icon: icon_for(item.is_dir),
                        name: truncate_text(&item.name, max_width),
                        path: None,
                    };
                }

                let content_width = max_width.saturating_sub(2);
                let name_width = (content_width * 2 / 5).clamp(4, content_width.saturating_sub(8));
                let path_width = content_width.saturating_sub(name_width);
                RowDisplay {
                    icon: icon_for(item.is_dir),
                    name: truncate_text(&item.name, name_width),
                    path: Some(truncate_text(
                        &shorten_path_for_row(item.path.as_path()),
                        path_width,
                    )),
                }
            }
        }
    }

    fn apply_local_filter(&mut self) {
        let query = self.query.trim().to_lowercase();
        self.filtered_indices = if query.is_empty() {
            (0..self.items.len()).collect()
        } else {
            self.items
                .iter()
                .enumerate()
                .filter(|(_, item)| item.search_name.contains(&query))
                .map(|(index, _)| index)
                .collect()
        };
    }

    fn apply_global_filter(&mut self) {
        if self.global_engine == GlobalSearchEngine::Spotlight {
            self.apply_spotlight_results();
            return;
        }

        let query = self.query.trim();
        if query.is_empty() {
            self.filtered_indices.clear();
            return;
        }
        let query = query.to_lowercase();

        let mut matches: Vec<(usize, i64)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                global_search::fuzzy_match_score_lowercase(&item.search_name, &query)
                    .map(|score| (index, score))
            })
            .collect();

        matches.sort_by(|left, right| {
            right
                .1
                .cmp(&left.1)
                .then_with(|| {
                    let left_item = &self.items[left.0];
                    let right_item = &self.items[right.0];
                    match (left_item.is_dir, right_item.is_dir) {
                        (true, false) => std::cmp::Ordering::Less,
                        (false, true) => std::cmp::Ordering::Greater,
                        _ => left_item.search_name.cmp(&right_item.search_name),
                    }
                })
                .then_with(|| self.items[left.0].path.cmp(&self.items[right.0].path))
        });

        self.filtered_indices = matches.into_iter().map(|(index, _)| index).collect();
    }

    fn switch_to_global(&mut self) {
        self.local_query = self.query.clone();
        self.refresh_global_source();
        self.query.clear();
        self.selected = 0;
        self.search_scope = SearchScope::Global;
        self.apply_filter();
    }

    fn switch_to_local(&mut self) {
        self.items.clone_from(&self.local_items);
        self.query.clone_from(&self.local_query);
        self.selected = 0;
        self.search_scope = SearchScope::Local;
        self.error = None;
        self.apply_filter();
    }

    fn selected_path_or_current(&self) -> PathBuf {
        self.selected_item()
            .map(|item| item.path.clone())
            .unwrap_or_else(|| self.current_path.clone())
    }

    fn resolved_global_roots(&self) -> Vec<PathBuf> {
        self.configured_global_roots
            .clone()
            .unwrap_or_else(global_search::default_roots)
    }

    fn resolved_global_index_path(&self) -> Option<PathBuf> {
        self.configured_global_index_path
            .clone()
            .or_else(global_search::default_cache_path)
    }

    fn start_global_index_build(&mut self, roots: Vec<PathBuf>, status: GlobalIndexStatus) {
        self.global_roots = roots;
        self.global_candidates.clear();
        self.global_scan = Some(global_search::begin_candidate_scan(&self.global_roots));
        self.global_index_status = status;
        self.items.clone_from(&self.global_candidates);
        self.selected = 0;
    }

    fn refresh_global_source(&mut self) {
        let roots = self.resolved_global_roots();
        if self.global_roots != roots {
            self.global_roots = roots.clone();
            self.global_candidates.clear();
            self.global_scan = None;
            self.global_index_status = GlobalIndexStatus::Ready;
        }

        match self.global_engine {
            GlobalSearchEngine::WayfinderIndex => {
                if self.global_scan.is_none() && self.global_candidates.is_empty() {
                    if let Some(cache_path) = self.resolved_global_index_path() {
                        let legacy_cache_path = if self.configured_global_index_path.is_none() {
                            global_search::legacy_cache_path()
                        } else {
                            None
                        };

                        match global_search::load_index_with_fallback(
                            &cache_path,
                            legacy_cache_path.as_deref(),
                            &roots,
                        ) {
                            Ok(Some(candidates)) => {
                                self.global_roots = roots;
                                self.global_candidates = candidates;
                                self.global_index_status = GlobalIndexStatus::CacheLoaded;
                                self.error = None;
                            }
                            Ok(None) => {
                                self.start_global_index_build(roots, GlobalIndexStatus::Indexing);
                            }
                            Err(error) => {
                                self.error =
                                    Some(format!("global index cache load failed: {error}"));
                                self.start_global_index_build(roots, GlobalIndexStatus::Indexing);
                            }
                        }
                    } else {
                        self.start_global_index_build(roots, GlobalIndexStatus::Indexing);
                    }
                }
                self.items.clone_from(&self.global_candidates);
            }
            GlobalSearchEngine::Spotlight => {
                self.global_roots = roots;
                self.items.clear();
                self.filtered_indices.clear();
                self.selected = 0;
            }
        }
    }

    fn apply_spotlight_results(&mut self) {
        let query = self.query.trim();
        if query.is_empty() {
            self.items.clear();
            self.filtered_indices.clear();
            self.folder_count = 0;
            return;
        }

        match global_search::search_spotlight(query, &self.global_roots) {
            Ok(results) => {
                self.items = results;
                self.error = None;
                self.filtered_indices = (0..self.items.len()).collect();
                self.folder_count = self.items.iter().filter(|item| item.is_dir).count();
            }
            Err(error) => {
                self.items.clear();
                self.filtered_indices.clear();
                self.error = Some(format!("spotlight search failed: {error}"));
                self.folder_count = 0;
            }
        }
    }
}

fn icon_for(is_dir: bool) -> &'static str {
    if is_dir { "📁" } else { "📄" }
}

fn shorten_display_path(mut path: String, max_width: usize) -> String {
    if let Some(home_dir) = env::var_os("HOME") {
        let home = PathBuf::from(home_dir).display().to_string();
        if path.starts_with(&home) {
            path = format!("~{}", &path[home.len()..]);
        }
    }

    if path.chars().count() <= max_width {
        return path;
    }

    let tail_len = max_width.saturating_sub(1).max(1);
    let tail: String = path
        .chars()
        .rev()
        .take(tail_len)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("…{}", tail)
}

fn shorten_path_for_row(path: &Path) -> String {
    let display = path.display().to_string();
    if let Some(home_dir) = env::var_os("HOME") {
        let home = PathBuf::from(home_dir).display().to_string();
        if display.starts_with(&home) {
            return format!("~{}", &display[home.len()..]);
        }
    }
    display
}

fn truncate_text(value: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }

    if value.chars().count() <= max_width {
        return value.to_string();
    }

    if max_width == 1 {
        return "…".to_string();
    }

    let tail_len = max_width.saturating_sub(1);
    let tail: String = value.chars().take(tail_len).collect();
    format!("{tail}…")
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::{App, ExitAction, SearchScope};

    #[test]
    fn local_row_display_uses_distinct_folder_and_file_icons() {
        let app = test_app();
        let folder = app
            .items
            .iter()
            .find(|item| item.is_dir)
            .expect("folder item");
        let file = app
            .items
            .iter()
            .find(|item| !item.is_dir)
            .expect("file item");

        let folder_row = app.row_display(folder, 40);
        let file_row = app.row_display(file, 40);

        assert_eq!(folder_row.icon, "📁");
        assert_eq!(file_row.icon, "📄");
    }

    #[test]
    fn global_row_display_uses_distinct_folder_and_file_icons() {
        let mut app = test_app();
        app.search_scope = SearchScope::Global;
        let folder = crate::fs::FileItem {
            name: "nested".to_string(),
            path: PathBuf::from("/tmp/nested"),
            is_dir: true,
            search_name: "nested".to_string(),
        };
        let file = app
            .items
            .iter()
            .find(|item| !item.is_dir)
            .expect("file item");

        let folder_row = app.row_display(&folder, 40);
        let file_row = app.row_display(file, 40);

        assert_eq!(folder_row.icon, "📁");
        assert_eq!(file_row.icon, "📄");
    }

    #[test]
    fn global_row_display_truncates_safely_for_tiny_widths() {
        let mut app = test_app();
        app.search_scope = SearchScope::Global;
        let item = app.items.first().expect("test item");

        let tiny = app.row_display(item, 0);
        assert!(tiny.name.is_empty());
        assert!(tiny.path.is_none());

        let narrow = app.row_display(item, 12);
        assert!(narrow.name.chars().count() <= 12);
        assert!(narrow.path.is_none());
    }

    #[test]
    fn global_row_display_truncates_name_and_path_within_width() {
        let mut app = test_app();
        app.search_scope = SearchScope::Global;
        let item = app.items.first().expect("test item");

        let display = app.row_display(item, 28);
        assert!(display.name.chars().count() <= 28);
        assert!(display.path.as_ref().expect("global path").chars().count() <= 28);
    }

    #[test]
    fn enter_selected_on_file_sets_open_file_exit_action() {
        let mut app = test_app();
        // items: [docs/ (dir), very-long-filename-for-ui-tests.txt (file)] after sort
        app.selected = 1;
        let expected_path = app.selected_item().expect("file item").path.clone();

        app.enter_selected();

        assert!(
            matches!(&app.exit_action, Some(ExitAction::OpenFile(path)) if *path == expected_path)
        );
    }

    #[test]
    fn enter_selected_on_directory_navigates_into_it() {
        let mut app = test_app();
        // selected=0 is docs/ after sort
        let expected_path = app.selected_item().expect("dir item").path.clone();

        app.enter_selected();

        assert_eq!(app.current_path, expected_path);
        assert!(app.exit_action.is_none());
    }

    #[test]
    fn action_reveal_selected_sets_reveal_in_finder_exit_action() {
        let mut app = test_app();
        let expected_path = app.selected_item().expect("item").path.clone();

        app.action_reveal_selected();

        assert!(
            matches!(&app.exit_action, Some(ExitAction::RevealInFinder(path)) if *path == expected_path)
        );
    }

    #[test]
    fn action_cd_with_file_selected_targets_parent_directory() {
        let mut app = test_app();
        // items: [docs/ (dir), very-long-filename-for-ui-tests.txt (file)] after sort
        app.selected = 1;
        let expected_cd = format!("cd:{}", app.current_path.display());

        app.action_cd_selected();

        assert!(
            matches!(&app.exit_action, Some(ExitAction::Emit(value)) if *value == expected_cd)
        );
    }

    #[test]
    fn action_cd_with_directory_selected_targets_that_directory() {
        let mut app = test_app();
        // selected=0 is docs/ after sort
        let docs_path = app.selected_item().expect("dir item").path.clone();
        let expected_cd = format!("cd:{}", docs_path.display());

        app.action_cd_selected();

        assert!(
            matches!(&app.exit_action, Some(ExitAction::Emit(value)) if *value == expected_cd)
        );
    }

    fn test_app() -> App {
        let root = temp_fixture_dir("ui-workspace");
        fs::create_dir_all(root.join("docs")).expect("create docs dir");
        fs::write(root.join("very-long-filename-for-ui-tests.txt"), "hello")
            .expect("create long file");

        let global_root = temp_fixture_dir("ui-global-root");
        let deep_dir = global_root
            .join("some")
            .join("very")
            .join("deeply")
            .join("nested")
            .join("folder");
        fs::create_dir_all(&deep_dir).expect("create global dirs");
        let global_file = deep_dir.join("disk-image-with-a-very-long-name.dmg");
        fs::write(&global_file, "hello").expect("create global file");
        let global_index_path = temp_fixture_dir("ui-global-index").join("global_index.json");

        App::new_for_test(root, vec![global_root], global_index_path).expect("create app")
    }

    fn temp_fixture_dir(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time before unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("wayfinder-app-test-{label}-{unique}"));
        if path.exists() {
            fs::remove_dir_all(&path).expect("remove existing temp dir");
        }
        fs::create_dir_all(&path).expect("create temp dir");
        path
    }
}
