use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

pub(super) const MAX_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy)]
pub(super) struct ScanWindow {
    first: Instant,
    pub deadline: Instant,
}

impl ScanWindow {
    // A long sequence of edits should neither trigger a full scan on every
    // character nor leave deleted names in the field until typing stops.
    pub fn edit(previous: Option<Self>, now: Instant, bytes: usize) -> Self {
        let first = previous.map_or(now, |window| window.first);
        let deadline = if bytes >= 128 * 1024 {
            (now + Duration::from_millis(135)).min(first + Duration::from_millis(320))
        } else {
            first + Duration::from_millis(55)
        };
        Self { first, deadline }
    }
}

pub(super) type Words = Arc<Vec<Arc<str>>>;
pub(super) type FileIndex = HashMap<PathBuf, (Option<SystemTime>, u64, Words)>;

pub(super) fn source(path: &Path) -> bool {
    if path.components().any(|part| {
        let part = part.as_os_str().to_string_lossy();
        part.starts_with('.')
            || matches!(
                part.as_ref(),
                "node_modules"
                    | "vendor"
                    | "build"
                    | "target"
                    | "dist"
                    | "out"
                    | "venv"
                    | "Pods"
                    | "DerivedData"
                    | "__pycache__"
                    | "site-packages"
                    | "third_party"
                    | "coverage"
            )
    }) {
        return false;
    }
    let lower = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    !lower.contains(".min.")
        && !lower.contains(".generated.")
        && !lower.contains(".bundle.")
        && matches!(
            lower.rsplit('.').next(),
            Some(
                "py" | "pyw"
                    | "pyi"
                    | "pyx"
                    | "rs"
                    | "ts"
                    | "tsx"
                    | "js"
                    | "jsx"
                    | "cjs"
                    | "mjs"
                    | "vue"
                    | "svelte"
                    | "go"
                    | "c"
                    | "cc"
                    | "cpp"
                    | "cxx"
                    | "h"
                    | "hh"
                    | "hpp"
                    | "cu"
                    | "cuh"
                    | "m"
                    | "mm"
                    | "java"
                    | "scala"
                    | "swift"
                    | "kt"
                    | "kts"
                    | "lua"
                    | "rb"
                    | "r"
                    | "jl"
                    | "php"
                    | "cs"
                    | "dart"
                    | "ex"
                    | "exs"
                    | "zig"
                    | "hs"
                    | "clj"
                    | "sql"
                    | "sh"
                    | "bash"
                    | "zsh"
                    | "fish"
                    | "pl"
                    | "gd"
                    | "ml"
                    | "html"
                    | "css"
                    | "scss"
                    | "wgsl"
                    | "glsl"
                    | "metal"
                    | "nim"
                    | "v"
                    | "d"
                    | "f90"
                    | "fs"
                    | "sol"
                    | "cr"
                    | "erl"
                    | "el"
                    | "lean"
            )
        )
}

pub(super) fn valid(name: &str) -> bool {
    if name.len() < 2
        || name.len() > 64
        || !name.split('.').all(|part| {
            part.as_bytes()
                .first()
                .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
                && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        })
    {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    if [
        "password",
        "passwd",
        "secret",
        "api_key",
        "apikey",
        "credential",
        "private_key",
        "access_token",
        "bearer",
    ]
    .iter()
    .any(|s| lower.contains(s))
    {
        return false;
    }
    !matches!(
        name,
        "function"
            | "fn"
            | "def"
            | "func"
            | "fun"
            | "new"
            | "while"
            | "for"
            | "if"
            | "do"
            | "match"
            | "switch"
            | "catch"
            | "else"
            | "elif"
            | "except"
            | "try"
            | "with"
            | "return"
            | "in"
            | "is"
            | "as"
            | "or"
            | "not"
            | "and"
            | "assert"
            | "require"
            | "print"
            | "super"
            | "self"
            | "this"
            | "constructor"
            | "__init__"
            | "type"
            | "sizeof"
            | "typeof"
            | "where"
            | "public"
            | "private"
            | "import"
            | "class"
            | "async"
            | "await"
            | "yield"
            | "from"
            | "Some"
            | "Ok"
            | "Err"
            | "let"
            | "const"
            | "None"
            | "int"
            | "bool"
            | "str"
            | "len"
            | "range"
            | "list"
            | "dict"
            | "tuple"
            | "void"
            | "case"
            | "default"
            | "delete"
            | "using"
            | "raise"
            | "throw"
            | "returning"
    )
}

fn skip_space(bytes: &[u8], mut i: usize) -> usize {
    while bytes.get(i).is_some_and(|b| matches!(b, b' ' | b'\t')) {
        i += 1
    }
    i
}

// Walk bytes once, including over comments and quoted literals. Collected spans
// are exclusively ASCII identifier bytes, even in a file containing Unicode.
pub(super) fn names(text: &str, python: bool) -> Vec<Arc<str>> {
    let b = text.as_bytes();
    let mut seen = HashMap::new();
    let mut result = Vec::new();
    let mut i = 0;
    let mut declaration = false;
    while let Some(&ch) = b.get(i) {
        if ch == b'#' || (!python && b[i..].starts_with(b"//")) {
            while i < b.len() && b[i] != b'\n' {
                i += 1
            }
            declaration = false;
        } else if b[i..].starts_with(b"/*") {
            i += 2;
            while i < b.len() && !b[i..].starts_with(b"*/") {
                i += 1
            }
            i += 2;
        } else if matches!(ch, b'"' | b'\'' | 96) {
            if !python
                && ch == b'\''
                && b.get(i + 1).is_some_and(u8::is_ascii_alphabetic)
                && b.get(i + 2) != Some(&ch)
            {
                i += 1;
                continue;
            }
            let q = if b[i..].starts_with(&[ch, ch, ch]) {
                3
            } else {
                1
            };
            let delimiter = &b[i..i + q];
            i += q;
            while i < b.len() {
                if b[i..].starts_with(delimiter) {
                    i += q;
                    break;
                }
                if b[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if q == 1 && b[i] == b'\n' && ch != 96 {
                    break;
                }
                i += 1;
            }
            declaration = false;
        } else if ch.is_ascii_alphabetic() || ch == b'_' {
            let start = i;
            while i < b.len()
                && (b[i].is_ascii_alphanumeric()
                    || b[i] == b'_'
                    || (b[i] == b'.'
                        && b.get(i + 1)
                            .is_some_and(|c| *c == b'_' || c.is_ascii_alphabetic())))
            {
                i += 1
            }
            let word = &text[start..i];
            let end = skip_space(b, i);
            let call = b.get(end) == Some(&b'(');
            let assignment = if b.get(end) == Some(&b'=') {
                let rhs = &b[skip_space(b, end + 1)..];
                rhs.starts_with(b"lambda ")
                    || rhs.starts_with(b"function")
                    || (rhs.starts_with(b"(")
                        && rhs
                            .iter()
                            .take(128)
                            .position(|c| *c == b')')
                            .is_some_and(|n| rhs[skip_space(rhs, n + 1)..].starts_with(b"=>")))
            } else {
                false
            };
            // Repeated calls are common. Validate a name only on the first
            // successful insertion, keeping rejected input out of the table.
            if (declaration || call || assignment)
                && let std::collections::hash_map::Entry::Vacant(entry) = seen.entry(word)
                && valid(word)
            {
                entry.insert(());
                result.push(Arc::from(word));
                if result.len() >= 4096 {
                    break;
                }
            }
            declaration = matches!(word, "def" | "fn" | "function" | "func" | "fun" | "defp");
        } else {
            if !ch.is_ascii_whitespace() || ch == b'\n' {
                declaration = false
            }
            i += 1;
        }
    }
    result
}

pub(super) fn read_source(root: &Path, path: &Path) -> Option<Words> {
    if !fs::canonicalize(path).ok()?.starts_with(root) {
        return None;
    }
    let info = fs::symlink_metadata(path).ok()?;
    if !info.is_file() || info.len() > MAX_BYTES {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let mut input = String::new();
    file.take(MAX_BYTES + 1).read_to_string(&mut input).ok()?;
    if input.len() as u64 > MAX_BYTES || input.as_bytes().contains(&0) {
        return None;
    }
    Some(sorted_names(
        &input,
        path.extension()
            .is_some_and(|s| s == "py" || s == "pyi" || s == "pyw" || s == "pyx"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_buffer_edits_coalesce_without_starving_removal() {
        let start = Instant::now();
        let mut pending = None;
        for ms in [0, 80, 160, 240, 300] {
            let now = start + Duration::from_millis(ms);
            let next = ScanWindow::edit(pending, now, 372528);
            assert_eq!(
                next.deadline.duration_since(start),
                Duration::from_millis((ms + 135).min(320))
            );
            pending = Some(next);
        }
        let reset = ScanWindow::edit(None, start + Duration::from_millis(400), 372528);
        assert_eq!(
            reset.deadline.duration_since(start),
            Duration::from_millis(535)
        );
    }

    #[test]
    fn small_edits_keep_the_previous_deadline() {
        let start = Instant::now();
        let first = ScanWindow::edit(None, start, 959);
        let next = ScanWindow::edit(Some(first), start + Duration::from_millis(20), 959);
        assert_eq!(next.deadline, start + Duration::from_millis(55));
    }

    #[test]
    fn duplicate_calls_keep_first_use_order_and_apply_filters() {
        let words = names(
            "first_call()\nobj.next()\nfirst_call()\napi_key()\n# omitted()\nobj.next()\nuse_it()\napi_key()\n",
            true,
        );
        assert_eq!(
            words.iter().map(|word| word.as_ref()).collect::<Vec<_>>(),
            ["first_call", "obj.next", "use_it"]
        );
    }

    #[test]
    fn full_names() {
        let v = names(
            "def attention(q):\n    # ignore()\n    '''never()'''\n    return torch.nn.functional.scaled_dot_product_attention(q,q,q) + q.size(1) // self.scale(q)\n",
            true,
        );
        assert_eq!(
            v.iter().map(|s| s.as_ref()).collect::<Vec<_>>(),
            [
                "attention",
                "torch.nn.functional.scaled_dot_product_attention",
                "q.size",
                "self.scale"
            ]
        );
    }
    #[test]
    fn filtering() {
        let v = names(
            "fn walk() { /* clear() */ run(); let v = \"fake()\"; run(); secret_key(); } // bad()\nconst gain = (x) => Math.sqrt(x);",
            false,
        );
        assert_eq!(
            v.iter().map(|s| s.as_ref()).collect::<Vec<_>>(),
            ["walk", "run", "gain", "Math.sqrt"]
        );
        for path in [
            "node_modules/x.js",
            ".env",
            "venv/pkg.py",
            "target/debug/x.rs",
            "lib/t.min.js",
            ".git/test.py",
            "a.key",
        ] {
            assert!(!source(Path::new(path)))
        }
        assert!(source(Path::new("src/attention.py")));
    }
}

// One count per file, regardless of the number of calls in that file. Keep
// dense slots so a random pick does not need to walk an entire project's map.
#[derive(Default)]
pub(super) struct Catalog {
    pub files: Arc<FileIndex>,
    live: HashMap<PathBuf, Words>,
    slots: HashMap<Arc<str>, (usize, usize)>,
    pub pool: Vec<Arc<str>>,
}

impl Catalog {
    pub fn from_disk(files: FileIndex) -> Self {
        let mut catalog = Self::default();
        for (_, _, words) in files.values() {
            catalog.add(words);
        }
        catalog.files = Arc::new(files);
        catalog
    }

    pub fn contains(&self, name: &str) -> bool {
        self.slots.contains_key(name)
    }

    fn add(&mut self, words: &Words) {
        for word in words.iter() {
            if let Some((_, count)) = self.slots.get_mut(word) {
                *count += 1;
            } else {
                self.slots.insert(word.clone(), (self.pool.len(), 1));
                self.pool.push(word.clone());
            }
        }
    }

    fn remove(&mut self, words: &Words) {
        for word in words.iter() {
            let Some((index, count)) = self.slots.get_mut(word) else {
                continue;
            };
            *count -= 1;
            if *count == 0 {
                let index = *index;
                self.slots.remove(word);
                self.pool.swap_remove(index);
                if let Some(moved) = self.pool.get(index)
                    && let Some(slot) = self.slots.get_mut(moved)
                {
                    slot.0 = index;
                }
            }
        }
    }

    pub fn overlay(&mut self, path: PathBuf, words: Words) {
        let previous = self
            .live
            .insert(path.clone(), words.clone())
            .or_else(|| self.files.get(&path).map(|entry| entry.2.clone()));
        if let Some(previous) = previous {
            if previous == words {
                return;
            }
            self.remove(&previous);
        }
        self.add(&words);
    }

    pub fn close(&mut self, path: &Path) {
        if let Some(words) = self.live.remove(path) {
            self.remove(&words);
            if let Some(disk) = self.files.get(path).map(|entry| entry.2.clone()) {
                self.add(&disk);
            }
        }
    }

    pub fn replace_disk(&mut self, mut newer: Self) -> Self {
        for (path, words) in self.live.drain() {
            newer.overlay(path, words);
        }
        std::mem::replace(self, newer)
    }
}

pub(super) fn sorted_names(text: &str, python: bool) -> Words {
    let mut words = names(text, python);
    words.sort_unstable();
    Arc::new(words)
}

pub(super) fn has_word(words: &Words, name: &str) -> bool {
    words
        .binary_search_by(|word| word.as_ref().cmp(name))
        .is_ok()
}

#[cfg(test)]
mod catalog_tests {
    use super::*;
    fn index(files: &[(&str, &str)]) -> Catalog {
        Catalog::from_disk(
            files
                .iter()
                .map(|(path, text)| {
                    (
                        PathBuf::from(path),
                        (None, text.len() as u64, sorted_names(text, true)),
                    )
                })
                .collect(),
        )
    }
    #[test]
    fn unsaved_rename_survives_refresh_and_undo() {
        let disk = [("net.py", "def encode():\n    torch.mm(a,b)")];
        let mut catalog = index(&disk);
        catalog.overlay(
            "net.py".into(),
            sorted_names("def decode():\n    torch.bmm(a,b)", true),
        );
        catalog.replace_disk(index(&disk));
        assert!(!catalog.contains("encode"));
        assert!(!catalog.contains("torch.mm"));
        assert!(catalog.contains("decode") && catalog.contains("torch.bmm"));
        catalog.overlay("net.py".into(), sorted_names("", true));
        assert!(catalog.pool.is_empty());
        catalog.overlay("net.py".into(), sorted_names(disk[0].1, true));
        assert!(catalog.contains("encode"));
        assert_eq!(catalog.pool.len(), 2);
    }
    #[test]
    fn shared_name_lives_until_last_reference() {
        let mut catalog = index(&[
            ("a.py", "fit();fit();calculate()"),
            ("b.py", "fit();go_on()"),
        ]);
        catalog.overlay("a.py".into(), sorted_names("", true));
        assert!(catalog.contains("fit") && !catalog.contains("calculate"));
        catalog.overlay("b.py".into(), sorted_names("go_on()", true));
        assert!(!catalog.contains("fit"));
        assert_eq!(catalog.pool.len(), 1);
        catalog.close(Path::new("a.py"));
        assert!(catalog.contains("calculate") && catalog.contains("fit"));
        catalog.replace_disk(index(&[("b.py", "go_on()")]));
        assert!(!catalog.contains("fit"));
        assert!(catalog.contains("go_on"));
    }
    #[test]
    fn save_then_close_and_remove_file() {
        let mut catalog = index(&[("a.py", "train();score()")]);
        catalog.overlay("a.py".into(), sorted_names("sample()", true));
        catalog.replace_disk(index(&[("a.py", "sample()")]));
        catalog.close(Path::new("a.py"));
        assert!(catalog.contains("sample") && !catalog.contains("score"));
        catalog.replace_disk(index(&[]));
        assert!(catalog.pool.is_empty() && catalog.slots.is_empty());
    }
}
