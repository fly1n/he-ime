use crate::{Dictionary, Rules};
use std::borrow::Cow;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

pub(super) const BUILTIN: &str = include_str!("../../data/flypy.tsv");
const MAX_EXTRA_BYTES: u64 = 256 * 1024;

pub(super) fn current() -> Arc<Dictionary> {
    static CACHE: OnceLock<Mutex<ReloadableDictionary>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| {
        let base = std::env::var_os("HE_IME_DICT")
            .and_then(|path| fs::read_to_string(path).ok())
            .map_or(Cow::Borrowed(BUILTIN), Cow::Owned);
        let path = std::env::var_os("LOCALAPPDATA").map(|dir| {
            let directory = PathBuf::from(dir).join("HeIME");
            let rime = directory.join("custom.dict.yaml");
            if rime.is_file() {
                rime
            } else {
                directory.join("extra-codes.tsv")
            }
        });
        Mutex::new(ReloadableDictionary::new(base, path))
    });
    cache
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .refresh()
}

struct ReloadableDictionary {
    base: Cow<'static, str>,
    path: Option<PathBuf>,
    extra: String,
    dictionary: Arc<Dictionary>,
}

impl ReloadableDictionary {
    fn new(base: Cow<'static, str>, path: Option<PathBuf>) -> Self {
        let extra = path
            .as_deref()
            .and_then(|p| read_extra(p).ok())
            .unwrap_or_default();
        Self {
            dictionary: Self::build(&base, &extra),
            base,
            path,
            extra,
        }
    }

    fn build(base: &str, extra: &str) -> Arc<Dictionary> {
        // Ignore a normal UTF-8 BOM before appending the extra dictionary.
        let extra = extra.trim_start_matches('\u{feff}');
        let data = if extra.is_empty() {
            Cow::Borrowed(base)
        } else {
            Cow::Owned(format!("{base}\n{extra}"))
        };
        Arc::new(Dictionary::from_tsv(&data, Rules::default()))
    }

    fn refresh(&mut self) -> Arc<Dictionary> {
        if let Some(extra) = self.path.as_deref().and_then(|p| read_extra(p).ok()) {
            if extra != self.extra {
                self.dictionary = Self::build(&self.base, &extra);
                self.extra = extra;
            }
        }
        self.dictionary.clone()
    }
}

fn read_extra(path: &Path) -> io::Result<String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        Err(error) => return Err(error),
    };
    let mut data = String::new();
    file.take(MAX_EXTRA_BYTES + 1).read_to_string(&mut data)?;
    if data.len() as u64 > MAX_EXTRA_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Extra dictionary is too large",
        ));
    }
    Ok(data)
}

#[cfg(test)]
#[test]
fn hot_reload_keeps_old_compositions_and_removes_deleted_words() {
    let path = std::env::temp_dir().join(format!(
        "he-ime-reload-{}-{}.tsv",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::write(&path, "升本\tugbf\n").unwrap();
    let mut cache = ReloadableDictionary::new(Cow::Borrowed("升班\tugbf\n"), Some(path.clone()));
    let previous = cache.refresh();
    assert_eq!(previous.menu("ugbf"), ["升班", "升本"]);
    assert!(Arc::ptr_eq(&previous, &cache.refresh()));
    fs::write(&path, "生本\tugbf\n").unwrap();
    assert_eq!(cache.refresh().menu("ugbf"), ["升班", "生本"]);
    assert_eq!(previous.menu("ugbf"), ["升班", "升本"]);
    fs::remove_file(&path).unwrap();
    assert_eq!(cache.refresh().menu("ugbf"), ["升班"]);
}

#[cfg(test)]
#[test]
fn personal_words_are_only_present_in_the_extra_dictionary() {
    use crate::Session;

    let words = [
        ("luui", "炉石"),
        ("gwwo", "给我"),
        ("bhwo", "帮我"),
        ("ugbf", "升本"),
        ("jbgk", "畸变怪"),
    ];
    let extra: String = words
        .iter()
        .map(|(code, word)| format!("{word}\t{code}\n"))
        .collect();
    let original = ReloadableDictionary::build(BUILTIN, "");
    let customized = ReloadableDictionary::build(BUILTIN, &extra);
    for (code, word) in words {
        assert!(original.menu(code).is_empty());
        assert_eq!(customized.menu(code), [word]);
        let mut session = Session::default();
        for key in code.chars() {
            session.key(&customized, key);
        }
        assert_eq!(session.output, word);
    }
}
