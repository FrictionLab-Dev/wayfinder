use std::{
    cmp::Ordering,
    env, fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct FileItem {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub search_name: String,
}

pub fn resolve_launch_path(explicit_path: Option<PathBuf>) -> PathBuf {
    resolve_launch_path_with(
        explicit_path,
        || env::current_dir().ok(),
        || env::var_os("HOME").map(PathBuf::from),
    )
}

pub fn resolve_start_path(start_path: PathBuf) -> io::Result<PathBuf> {
    let absolute_path = fs::canonicalize(start_path)?;
    let metadata = fs::metadata(&absolute_path)?;
    if metadata.is_dir() {
        Ok(absolute_path)
    } else {
        Ok(absolute_path
            .parent()
            .unwrap_or(Path::new("/"))
            .to_path_buf())
    }
}

pub fn list_directory(path: &Path) -> io::Result<Vec<FileItem>> {
    let mut items = Vec::new();

    for entry_result in fs::read_dir(path)? {
        let entry = entry_result?;
        let name = entry.file_name().to_string_lossy().to_string();
        if should_hide(&name) {
            continue;
        }

        let item_path = entry.path();
        let metadata = match fs::symlink_metadata(&item_path) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };

        if metadata.file_type().is_symlink() {
            continue;
        }

        let is_dir = metadata.is_dir();
        items.push(build_item(name, item_path, is_dir));
    }

    sort_items(&mut items);
    Ok(items)
}

#[derive(Debug)]
pub struct RecursiveSearchScanner {
    pending: Vec<fs::ReadDir>,
}

impl RecursiveSearchScanner {
    pub fn new(roots: &[PathBuf]) -> Self {
        let mut pending = Vec::new();

        for root in roots.iter().rev() {
            let metadata = match fs::symlink_metadata(root) {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };

            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                continue;
            }

            let read_dir = match fs::read_dir(root) {
                Ok(read_dir) => read_dir,
                Err(_) => continue,
            };

            pending.push(read_dir);
        }

        Self { pending }
    }

    pub fn is_finished(&self) -> bool {
        self.pending.is_empty()
    }

    pub fn scan_batch(&mut self, items: &mut Vec<FileItem>, max_entries: usize) {
        let mut processed = 0;

        while processed < max_entries {
            let Some(read_dir) = self.pending.last_mut() else {
                break;
            };

            match read_dir.next() {
                Some(Ok(entry)) => {
                    processed += 1;

                    let name = entry.file_name().to_string_lossy().to_string();
                    if should_hide(&name) {
                        continue;
                    }

                    let entry_path = entry.path();
                    let metadata = match fs::symlink_metadata(&entry_path) {
                        Ok(metadata) => metadata,
                        Err(_) => continue,
                    };

                    if metadata.file_type().is_symlink() {
                        continue;
                    }

                    let is_dir = metadata.is_dir();
                    items.push(build_item(name, entry_path.clone(), is_dir));

                    if is_dir && let Ok(child_dir) = fs::read_dir(&entry_path) {
                        self.pending.push(child_dir);
                    }
                }
                Some(Err(_)) => {
                    processed += 1;
                }
                None => {
                    self.pending.pop();
                }
            }
        }
    }
}

fn build_item(name: String, path: PathBuf, is_dir: bool) -> FileItem {
    FileItem {
        search_name: name.to_lowercase(),
        name,
        path,
        is_dir,
    }
}

pub fn sort_items(items: &mut [FileItem]) {
    items.sort_by(compare_items);
}

fn compare_items(left: &FileItem, right: &FileItem) -> Ordering {
    match (left.is_dir, right.is_dir) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => left
            .search_name
            .cmp(&right.search_name)
            .then_with(|| left.path.cmp(&right.path)),
    }
}

fn should_hide(name: &str) -> bool {
    if name.starts_with('.') {
        return true;
    }

    matches!(
        name,
        "target"
            | "node_modules"
            | "build"
            | "dist"
            | "DerivedData"
            | "__pycache__"
    ) || name.starts_with("cmake-build-")
}

fn resolve_launch_path_with<CurrentDir, HomeDir>(
    explicit_path: Option<PathBuf>,
    current_dir: CurrentDir,
    home_dir: HomeDir,
) -> PathBuf
where
    CurrentDir: FnOnce() -> Option<PathBuf>,
    HomeDir: FnOnce() -> Option<PathBuf>,
{
    if let Some(path) = explicit_path {
        return path;
    }

    if let Some(path) = current_dir()
        && path.is_dir()
    {
        return path;
    }

    if let Some(home) = home_dir()
        && home.is_dir()
    {
        let desktop = home.join("Desktop");
        if desktop.is_dir() {
            return desktop;
        }

        return home;
    }

    PathBuf::from(".")
}

#[cfg(test)]
mod tests {
    use super::{resolve_launch_path_with, should_hide};
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn launch_path_prefers_explicit_argument() {
        let explicit = PathBuf::from("/tmp/with spaces/project");
        let resolved = resolve_launch_path_with(
            Some(explicit.clone()),
            || Some(PathBuf::from("/tmp/other")),
            || Some(PathBuf::from("/tmp/home")),
        );

        assert_eq!(resolved, explicit);
    }

    #[test]
    fn launch_path_uses_current_directory_when_available() {
        let fixture = temp_fixture_dir("cwd");

        let resolved = resolve_launch_path_with(None, || Some(fixture.clone()), || None);

        assert_eq!(resolved, fixture);

        let _ = fs::remove_dir_all(&fixture);
    }

    #[test]
    fn launch_path_falls_back_to_desktop_when_current_directory_is_unavailable() {
        let home = temp_fixture_dir("desktop-home");
        let desktop = home.join("Desktop");
        fs::create_dir_all(&desktop).expect("create desktop fixture");

        let resolved = resolve_launch_path_with(
            None,
            || Some(home.join("missing-project")),
            || Some(home.clone()),
        );

        assert_eq!(resolved, desktop);

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn launch_path_falls_back_to_home_when_desktop_is_unavailable() {
        let home = temp_fixture_dir("home");

        let resolved = resolve_launch_path_with(None, || None, || Some(home.clone()));

        assert_eq!(resolved, home);

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn launch_path_falls_back_to_dot_when_home_is_unavailable() {
        let resolved = resolve_launch_path_with(
            None,
            || None,
            || Some(PathBuf::from("/definitely/missing/home")),
        );

        assert_eq!(resolved, PathBuf::from("."));
    }

    #[test]
    fn should_hide_dotfiles() {
        assert!(should_hide(".hidden"));
        assert!(should_hide(".git"));
        assert!(should_hide(".cache"));
        assert!(should_hide(".DS_Store"));
    }

    #[test]
    fn should_hide_noisy_build_dirs() {
        assert!(should_hide("target"));
        assert!(should_hide("node_modules"));
        assert!(should_hide("build"));
        assert!(should_hide("dist"));
        assert!(should_hide("DerivedData"));
        assert!(should_hide("__pycache__"));
    }

    #[test]
    fn should_hide_cmake_build_prefix() {
        assert!(should_hide("cmake-build-debug"));
        assert!(should_hide("cmake-build-release"));
        assert!(!should_hide("cmake-artifacts"));
    }

    #[test]
    fn should_not_hide_normal_names() {
        assert!(!should_hide("src"));
        assert!(!should_hide("docs"));
        assert!(!should_hide("README.md"));
        assert!(!should_hide("main.rs"));
    }

    #[test]
    fn resolve_start_path_with_file_returns_parent_directory() {
        let dir = temp_fixture_dir("resolve-start-file");
        let file = dir.join("test.txt");
        fs::write(&file, "hello").expect("create file");

        let resolved = super::resolve_start_path(file).expect("resolve file path");
        assert_eq!(resolved, fs::canonicalize(&dir).expect("canonical dir"));
    }

    #[test]
    fn resolve_start_path_with_directory_returns_directory() {
        let dir = temp_fixture_dir("resolve-start-dir");

        let resolved = super::resolve_start_path(dir.clone()).expect("resolve dir path");
        assert_eq!(resolved, fs::canonicalize(&dir).expect("canonical dir"));
    }

    #[test]
    fn list_directory_returns_error_for_missing_path() {
        let missing = PathBuf::from("/tmp/wayfinder-fs-test-definitely-missing-path-xyz");
        let result = super::list_directory(&missing);
        assert!(result.is_err());
    }

    #[test]
    fn list_directory_hides_dotfiles_and_noisy_dirs() {
        let dir = temp_fixture_dir("list-hidden");
        fs::write(dir.join(".hidden"), "").expect("create dotfile");
        fs::write(dir.join("visible.txt"), "").expect("create visible file");
        fs::create_dir_all(dir.join("node_modules")).expect("create node_modules");
        fs::create_dir_all(dir.join("src")).expect("create src dir");

        let items = super::list_directory(&dir).expect("list directory");
        let names: Vec<&str> = items.iter().map(|item| item.name.as_str()).collect();

        assert!(names.contains(&"visible.txt"), "visible file should appear");
        assert!(names.contains(&"src"), "src dir should appear");
        assert!(!names.contains(&".hidden"), "dotfile should be hidden");
        assert!(
            !names.contains(&"node_modules"),
            "node_modules should be hidden"
        );
    }

    fn temp_fixture_dir(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock should be after unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("wayfinder-fs-test-{label}-{unique}"));
        fs::create_dir_all(&path).expect("create fixture dir");
        path
    }
}
