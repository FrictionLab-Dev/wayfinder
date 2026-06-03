use std::{
    collections::{BTreeMap, HashSet},
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::fs::{FileItem, RecursiveSearchScanner};

const GLOBAL_INDEX_VERSION: u64 = 1;
const SPOTLIGHT_RESULT_LIMIT: usize = 500;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GlobalSearchEngine {
    WayfinderIndex,
    Spotlight,
}

impl GlobalSearchEngine {
    pub fn label(self) -> &'static str {
        match self {
            Self::WayfinderIndex => "wayfinder index",
            Self::Spotlight => "spotlight",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::WayfinderIndex => Self::Spotlight,
            Self::Spotlight => Self::WayfinderIndex,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GlobalIndexStatus {
    Ready,
    CacheLoaded,
    Indexing,
    Rebuilding,
}

impl GlobalIndexStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ready => "index ready",
            Self::CacheLoaded => "cache loaded",
            Self::Indexing => "indexing…",
            Self::Rebuilding => "rebuilding…",
        }
    }
}

pub fn default_roots() -> Vec<PathBuf> {
    let Some(home_dir) = env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };

    // TODO: Load custom global roots from
    // ~/Library/Application Support/Friction Lab/Wayfinder/wayfinder.toml
    // when Wayfinder grows a small configuration layer. For now we keep the
    // search conservative and limited to the default user-facing roots below.
    ["Desktop", "Documents", "Downloads"]
        .into_iter()
        .map(|segment| home_dir.join(segment))
        .filter(|path| path.exists())
        .collect()
}

pub fn default_cache_path() -> Option<PathBuf> {
    let home_dir = env::var_os("HOME").map(PathBuf::from)?;
    Some(
        home_dir
            .join("Library")
            .join("Caches")
            .join("Friction Lab")
            .join("Wayfinder")
            .join("global_index.json"),
    )
}

pub fn legacy_cache_path() -> Option<PathBuf> {
    let home_dir = env::var_os("HOME").map(PathBuf::from)?;
    Some(
        home_dir
            .join("Library")
            .join("Caches")
            .join("PathPilot")
            .join("pnav")
            .join("global_index.json"),
    )
}

pub fn roots_label(roots: &[PathBuf]) -> String {
    if roots.is_empty() {
        return "no global roots".to_string();
    }

    roots
        .iter()
        .filter_map(|root| {
            root.file_name()
                .map(|name| name.to_string_lossy().to_string())
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

pub fn begin_candidate_scan(roots: &[PathBuf]) -> RecursiveSearchScanner {
    RecursiveSearchScanner::new(roots)
}

pub fn search_spotlight(query: &str, roots: &[PathBuf]) -> io::Result<Vec<FileItem>> {
    search_spotlight_with(query, roots, SPOTLIGHT_RESULT_LIMIT, run_mdfind)
}

fn search_spotlight_with<F>(
    query: &str,
    roots: &[PathBuf],
    limit: usize,
    runner: F,
) -> io::Result<Vec<FileItem>>
where
    F: FnOnce(&str, &[PathBuf], usize) -> io::Result<Vec<PathBuf>>,
{
    let Some(query_expression) = build_spotlight_query(query) else {
        return Ok(Vec::new());
    };

    let paths = runner(&query_expression, roots, limit)?;
    Ok(paths
        .into_iter()
        .take(limit)
        .map(|path| {
            let metadata = fs::metadata(&path).ok();
            let is_dir = metadata.as_ref().is_some_and(|metadata| metadata.is_dir());
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());

            FileItem {
                search_name: name.to_lowercase(),
                name,
                path,
                is_dir,
            }
        })
        .collect())
}

fn build_spotlight_query(query: &str) -> Option<String> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }

    let escaped = query.chars().fold(String::new(), |mut escaped, ch| {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '*' => escaped.push_str("\\*"),
            '?' => escaped.push_str("\\?"),
            ch => escaped.push(ch),
        }
        escaped
    });

    Some(format!("kMDItemFSName == \"*{escaped}*\"cd"))
}

fn run_mdfind(query_expression: &str, roots: &[PathBuf], limit: usize) -> io::Result<Vec<PathBuf>> {
    let mut command = Command::new("mdfind");
    command.arg("-0");
    for root in roots {
        command.arg("-onlyin").arg(root);
    }
    command.arg(query_expression);

    let output = command.output()?;
    if !output.status.success() {
        return Err(io::Error::other("mdfind returned a non-zero exit status"));
    }

    let mut seen = HashSet::new();
    let mut paths = Vec::new();
    for entry in output.stdout.split(|byte| *byte == 0) {
        if entry.is_empty() {
            continue;
        }

        let path = PathBuf::from(String::from_utf8_lossy(entry).to_string());
        if seen.insert(path.clone()) {
            paths.push(path);
            if paths.len() >= limit {
                break;
            }
        }
    }

    Ok(paths)
}

pub fn load_index(cache_path: &Path, roots: &[PathBuf]) -> io::Result<Option<Vec<FileItem>>> {
    let contents = match fs::read_to_string(cache_path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };

    let root_value = match JsonParser::new(&contents).parse() {
        Ok(value) => value,
        Err(_) => return Ok(None),
    };

    let JsonValue::Object(object) = root_value else {
        return Ok(None);
    };

    let Some(version) = object.get("version").and_then(JsonValue::as_u64) else {
        return Ok(None);
    };
    if version != GLOBAL_INDEX_VERSION {
        return Ok(None);
    }

    let expected_roots = roots
        .iter()
        .map(|path| path.display().to_string())
        .collect::<Vec<_>>();
    let Some(saved_roots) = object.get("global_roots").and_then(json_array_as_strings) else {
        return Ok(None);
    };
    if saved_roots != expected_roots {
        return Ok(None);
    }

    let Some(candidate_values) = object.get("candidates").and_then(JsonValue::as_array) else {
        return Ok(None);
    };

    let mut candidates = Vec::with_capacity(candidate_values.len());
    for candidate_value in candidate_values {
        let JsonValue::Object(candidate) = candidate_value else {
            return Ok(None);
        };

        let Some(name) = candidate.get("name").and_then(JsonValue::as_str) else {
            return Ok(None);
        };
        let Some(path) = candidate.get("path").and_then(JsonValue::as_str) else {
            return Ok(None);
        };
        let Some(is_dir) = candidate.get("is_dir").and_then(JsonValue::as_bool) else {
            return Ok(None);
        };
        let Some(search_name) = candidate.get("search_name").and_then(JsonValue::as_str) else {
            return Ok(None);
        };

        candidates.push(FileItem {
            name: name.to_string(),
            path: PathBuf::from(path),
            is_dir,
            search_name: search_name.to_string(),
        });
    }

    Ok(Some(candidates))
}

pub fn load_index_with_fallback(
    cache_path: &Path,
    legacy_cache_path: Option<&Path>,
    roots: &[PathBuf],
) -> io::Result<Option<Vec<FileItem>>> {
    if let Some(candidates) = load_index(cache_path, roots)? {
        return Ok(Some(candidates));
    }

    if cache_path.exists() {
        return Ok(None);
    }

    let Some(legacy_cache_path) = legacy_cache_path else {
        return Ok(None);
    };
    if legacy_cache_path == cache_path {
        return Ok(None);
    }

    load_index(legacy_cache_path, roots)
}

pub fn save_index(cache_path: &Path, roots: &[PathBuf], candidates: &[FileItem]) -> io::Result<()> {
    if let Some(parent) = cache_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut json = String::new();
    json.push_str("{\n");
    json.push_str(&format!("  \"version\": {},\n", GLOBAL_INDEX_VERSION));
    json.push_str(&format!(
        "  \"generated_timestamp\": {},\n",
        current_unix_timestamp()
    ));

    json.push_str("  \"global_roots\": [\n");
    for (index, root) in roots.iter().enumerate() {
        json.push_str("    ");
        json.push_str(&json_string(&root.display().to_string()));
        if index + 1 < roots.len() {
            json.push(',');
        }
        json.push('\n');
    }
    json.push_str("  ],\n");

    json.push_str("  \"candidates\": [\n");
    for (index, candidate) in candidates.iter().enumerate() {
        json.push_str("    {\n");
        json.push_str(&format!(
            "      \"name\": {},\n",
            json_string(&candidate.name)
        ));
        json.push_str(&format!(
            "      \"path\": {},\n",
            json_string(&candidate.path.display().to_string())
        ));
        json.push_str(&format!("      \"is_dir\": {},\n", candidate.is_dir));
        json.push_str(&format!(
            "      \"search_name\": {}\n",
            json_string(&candidate.search_name)
        ));
        json.push_str("    }");
        if index + 1 < candidates.len() {
            json.push(',');
        }
        json.push('\n');
    }
    json.push_str("  ]\n");
    json.push_str("}\n");

    fs::write(cache_path, json)
}

#[cfg(test)]
pub fn fuzzy_match_score(candidate_name: &str, query: &str) -> Option<i64> {
    let candidate = candidate_name.to_lowercase();
    let query = query.trim().to_lowercase();
    fuzzy_match_score_lowercase(&candidate, &query)
}

pub(crate) fn fuzzy_match_score_lowercase(candidate: &str, query: &str) -> Option<i64> {
    if query.is_empty() {
        return None;
    }

    if let Some(position) = candidate.find(query) {
        let exact_bonus = 10_000_i64;
        let position_bonus = 500_i64.saturating_sub(position as i64 * 5);
        let length_penalty = candidate.len().saturating_sub(query.len()) as i64;
        return Some(exact_bonus + position_bonus - length_penalty);
    }

    let mut query_chars = query.chars();
    let mut current = query_chars.next()?;
    let mut score = 0_i64;
    let mut contiguous_run = 0_i64;

    for (index, candidate_char) in candidate.chars().enumerate() {
        if candidate_char == current {
            contiguous_run += 1;
            score += 100 + contiguous_run * 15;

            if index == 0 {
                score += 40;
            }

            current = match query_chars.next() {
                Some(next) => next,
                None => return Some(score - candidate.len() as i64),
            };
        } else {
            contiguous_run = 0;
        }
    }

    None
}

fn current_unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn json_string(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len() + 2);
    escaped.push('"');
    for ch in value.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            ch if ch.is_control() => escaped.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => escaped.push(ch),
        }
    }
    escaped.push('"');
    escaped
}

fn json_array_as_strings(value: &JsonValue) -> Option<Vec<String>> {
    value
        .as_array()?
        .iter()
        .map(|item| item.as_str().map(ToOwned::to_owned))
        .collect()
}

#[derive(Clone, Debug)]
enum JsonValue {
    Object(BTreeMap<String, JsonValue>),
    Array(Vec<JsonValue>),
    String(String),
    Number(u64),
    Bool(bool),
    Null,
}

impl JsonValue {
    fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            Self::Array(value) => Some(value),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Number(value) => Some(*value),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    index: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            index: 0,
        }
    }

    fn parse(mut self) -> Result<JsonValue, ()> {
        let value = self.parse_value()?;
        self.skip_whitespace();
        if self.index == self.bytes.len() {
            Ok(value)
        } else {
            Err(())
        }
    }

    fn parse_value(&mut self) -> Result<JsonValue, ()> {
        self.skip_whitespace();
        let Some(byte) = self.peek() else {
            return Err(());
        };

        match byte {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => self.parse_string().map(JsonValue::String),
            b't' | b'f' => self.parse_bool().map(JsonValue::Bool),
            b'n' => {
                self.parse_null()?;
                Ok(JsonValue::Null)
            }
            b'0'..=b'9' => self.parse_number().map(JsonValue::Number),
            _ => Err(()),
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, ()> {
        self.expect(b'{')?;
        let mut object = BTreeMap::new();
        self.skip_whitespace();

        if self.peek() == Some(b'}') {
            self.index += 1;
            return Ok(JsonValue::Object(object));
        }

        loop {
            self.skip_whitespace();
            let key = self.parse_string()?;
            self.skip_whitespace();
            self.expect(b':')?;
            let value = self.parse_value()?;
            object.insert(key, value);

            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.index += 1;
                }
                Some(b'}') => {
                    self.index += 1;
                    return Ok(JsonValue::Object(object));
                }
                _ => return Err(()),
            }
        }
    }

    fn parse_array(&mut self) -> Result<JsonValue, ()> {
        self.expect(b'[')?;
        let mut array = Vec::new();
        self.skip_whitespace();

        if self.peek() == Some(b']') {
            self.index += 1;
            return Ok(JsonValue::Array(array));
        }

        loop {
            let value = self.parse_value()?;
            array.push(value);
            self.skip_whitespace();

            match self.peek() {
                Some(b',') => {
                    self.index += 1;
                }
                Some(b']') => {
                    self.index += 1;
                    return Ok(JsonValue::Array(array));
                }
                _ => return Err(()),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, ()> {
        self.expect(b'"')?;
        let mut value = String::new();

        while let Some(byte) = self.peek() {
            match byte {
                b'"' => {
                    self.index += 1;
                    return Ok(value);
                }
                b'\\' => {
                    self.index += 1;
                    let Some(escaped) = self.next() else {
                        return Err(());
                    };
                    match escaped {
                        b'"' => value.push('"'),
                        b'\\' => value.push('\\'),
                        b'/' => value.push('/'),
                        b'b' => value.push('\u{0008}'),
                        b'f' => value.push('\u{000C}'),
                        b'n' => value.push('\n'),
                        b'r' => value.push('\r'),
                        b't' => value.push('\t'),
                        b'u' => {
                            let codepoint = self.parse_unicode_escape()?;
                            value.push(codepoint);
                        }
                        _ => return Err(()),
                    }
                }
                byte if byte < 0x20 => return Err(()),
                _ => value.push(self.parse_utf8_char()?),
            }
        }

        Err(())
    }

    fn parse_unicode_escape(&mut self) -> Result<char, ()> {
        let mut value = 0_u32;
        for _ in 0..4 {
            let Some(byte) = self.next() else {
                return Err(());
            };
            value = value * 16
                + match byte {
                    b'0'..=b'9' => (byte - b'0') as u32,
                    b'a'..=b'f' => (byte - b'a' + 10) as u32,
                    b'A'..=b'F' => (byte - b'A' + 10) as u32,
                    _ => return Err(()),
                };
        }
        char::from_u32(value).ok_or(())
    }

    fn parse_bool(&mut self) -> Result<bool, ()> {
        if self.consume_bytes(b"true") {
            Ok(true)
        } else if self.consume_bytes(b"false") {
            Ok(false)
        } else {
            Err(())
        }
    }

    fn parse_null(&mut self) -> Result<(), ()> {
        if self.consume_bytes(b"null") {
            Ok(())
        } else {
            Err(())
        }
    }

    fn parse_number(&mut self) -> Result<u64, ()> {
        let start = self.index;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.index += 1;
        }

        std::str::from_utf8(&self.bytes[start..self.index])
            .ok()
            .and_then(|digits| digits.parse::<u64>().ok())
            .ok_or(())
    }

    fn parse_utf8_char(&mut self) -> Result<char, ()> {
        let remaining = &self.bytes[self.index..];
        let decoded = std::str::from_utf8(remaining).map_err(|_| ())?;
        let ch = decoded.chars().next().ok_or(())?;
        self.index += ch.len_utf8();
        Ok(ch)
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.index += 1;
        }
    }

    fn consume_bytes(&mut self, expected: &[u8]) -> bool {
        if self.bytes.get(self.index..self.index + expected.len()) == Some(expected) {
            self.index += expected.len();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: u8) -> Result<(), ()> {
        match self.next() {
            Some(byte) if byte == expected => Ok(()),
            _ => Err(()),
        }
    }

    fn next(&mut self) -> Option<u8> {
        let value = self.bytes.get(self.index).copied()?;
        self.index += 1;
        Some(value)
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.index).copied()
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    use crate::fs::FileItem;

    use super::{
        GlobalIndexStatus, GlobalSearchEngine, build_spotlight_query, default_cache_path,
        fuzzy_match_score, load_index, save_index, search_spotlight_with,
    };

    #[test]
    fn prefers_exact_substring_matches() {
        let exact = fuzzy_match_score("Wayfinder", "way").expect("expected match");
        let loose = fuzzy_match_score("ProjectAlphaThing", "pat").expect("expected match");
        assert!(exact > loose);
    }

    #[test]
    fn rejects_non_matching_queries() {
        assert!(fuzzy_match_score("Wayfinder", "zzz").is_none());
    }

    #[test]
    fn missing_cache_file_returns_none() {
        let cache_path = temp_path("missing-cache").join("global_index.json");
        let roots = vec![PathBuf::from("/tmp/Desktop")];

        let loaded = load_index(&cache_path, &roots).expect("load missing cache");

        assert!(loaded.is_none());
    }

    #[test]
    fn malformed_cache_file_returns_none() {
        let dir = temp_path("malformed-cache");
        let cache_path = dir.join("global_index.json");
        fs::create_dir_all(&dir).expect("create malformed cache dir");
        fs::write(&cache_path, "{ definitely not valid json").expect("write malformed cache");

        let loaded = load_index(&cache_path, &[dir.clone()]).expect("load malformed cache");

        assert!(loaded.is_none());
    }

    #[test]
    fn cache_save_load_roundtrip_preserves_candidates() {
        let dir = temp_path("roundtrip-cache");
        let cache_path = dir.join("global_index.json");
        let roots = vec![dir.join("Desktop"), dir.join("Documents")];
        let candidates = vec![
            FileItem {
                name: "alpha.rs".to_string(),
                path: dir.join("Desktop").join("alpha.rs"),
                is_dir: false,
                search_name: "alpha.rs".to_string(),
            },
            FileItem {
                name: "src".to_string(),
                path: dir.join("Documents").join("src"),
                is_dir: true,
                search_name: "src".to_string(),
            },
        ];

        save_index(&cache_path, &roots, &candidates).expect("save index");
        let loaded = load_index(&cache_path, &roots)
            .expect("load index")
            .expect("index should exist");

        assert_eq!(loaded.len(), candidates.len());
        assert_eq!(loaded[0].name, candidates[0].name);
        assert_eq!(loaded[0].path, candidates[0].path);
        assert_eq!(loaded[1].is_dir, candidates[1].is_dir);
        assert_eq!(loaded[1].search_name, candidates[1].search_name);
    }

    #[test]
    fn default_cache_path_uses_library_caches_layout() {
        let path = default_cache_path();
        if let Some(path) = path {
            assert!(path.ends_with("Library/Caches/Friction Lab/Wayfinder/global_index.json"));
        }
    }

    #[test]
    fn status_labels_cover_rebuild_flow() {
        assert_eq!(GlobalIndexStatus::CacheLoaded.label(), "cache loaded");
        assert_eq!(GlobalIndexStatus::Indexing.label(), "indexing…");
        assert_eq!(GlobalIndexStatus::Rebuilding.label(), "rebuilding…");
    }

    #[test]
    fn spotlight_query_builder_escapes_simple_strings_safely() {
        let query = build_spotlight_query("foo\"bar\\baz*?").expect("spotlight query");

        assert_eq!(query, "kMDItemFSName == \"*foo\\\"bar\\\\baz\\*\\?*\"cd");
    }

    #[test]
    fn empty_spotlight_query_does_not_run_search() {
        let mut called = false;
        let results = search_spotlight_with("   ", &[], 10, |_, _, _| {
            called = true;
            Ok(Vec::new())
        })
        .expect("empty spotlight query");

        assert!(!called);
        assert!(results.is_empty());
    }

    #[test]
    fn default_global_engine_is_wayfinder_index() {
        assert_eq!(
            GlobalSearchEngine::WayfinderIndex.label(),
            "wayfinder index"
        );
    }

    fn temp_path(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time before unix epoch")
            .as_nanos();
        std::env::temp_dir().join(format!("wayfinder-global-search-{label}-{unique}"))
    }
}
