use std::{
    cmp::Ordering,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct FileItem {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub search_name: String,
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
        ".git"
            | "target"
            | "node_modules"
            | "build"
            | "dist"
            | "DerivedData"
            | "__pycache__"
            | ".cache"
    ) || name.starts_with("cmake-build-")
}
