// SPDX-License-Identifier: GPL-3.0-or-later
//! What Globe remembers: settings, bookmarks, history and the last session. The engine keeps cookies, site data,
//! permissions and zoom levels in its own profile.
use gtk::glib;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{cell::RefCell, collections::HashSet, ffi::OsString, fs, os::unix::ffi::{OsStrExt, OsStringExt}, path::{Path, PathBuf}};

pub struct SearchEngine {
    pub name: &'static str,
    pub url: &'static str,
}
impl SearchEngine {
    pub fn search(&self, query: &str) -> String {
        self.url.replace("{}", &glib::Uri::escape_string(query.trim(), None, false))
    }
}
pub const SEARCH_ENGINES: &[SearchEngine] = &[
    SearchEngine { name: "DuckDuckGo", url: "https://duckduckgo.com/?q={}" },
    SearchEngine { name: "Google", url: "https://www.google.com/search?q={}" },
    SearchEngine { name: "Bing", url: "https://www.bing.com/search?q={}" },
    SearchEngine { name: "Brave", url: "https://search.brave.com/search?q={}" },
    SearchEngine { name: "Ecosia", url: "https://www.ecosia.org/search?q={}" },
    SearchEngine { name: "Startpage", url: "https://www.startpage.com/search?q={}" },
    SearchEngine { name: "Wikipedia", url: "https://en.wikipedia.org/w/index.php?search={}" },
];

#[derive(Clone, Debug)]
pub struct Page {
    pub url: String,
    pub title: String,
}

/// A download that is over, whether or not it was completed.
#[derive(Clone, Debug)]
pub struct Download {
    pub id: i64,
    pub url: String,
    pub path: PathBuf,
    pub size: i64,
    pub status: i64,
    pub time: i64,
}

struct Store {
    settings: Value,
    bookmarks: Vec<Page>,
    history: Connection,
}

thread_local!(static STORE: RefCell<Option<Store>> = const { RefCell::new(None) });

pub fn data_dir() -> PathBuf {
    std::env::var_os("GLOBE_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| glib::user_data_dir().join("globe"))
}

fn read(name: &str) -> Option<Value> {
    serde_json::from_slice(&fs::read(data_dir().join(name)).ok()?).ok()
}

/// Replaces a file in one step, so that a crash leaves either the old one or the new one.
fn write(name: &str, value: &Value) {
    let path = data_dir().join(name);
    let temporary = path.with_extension("tmp");
    let text = serde_json::to_vec_pretty(value).unwrap();
    if let Err(error) = fs::write(&temporary, text).and_then(|_| fs::rename(&temporary, &path)) {
        eprintln!("Globe: cannot save {}: {error}", path.display());
    }
}

fn open_history(path: &Path) -> rusqlite::Result<Connection> {
    let database = Connection::open(path)?;
    database.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;
         CREATE TABLE IF NOT EXISTS pages (url TEXT PRIMARY KEY, title TEXT NOT NULL DEFAULT '',
             visits INTEGER NOT NULL DEFAULT 0, last_visit INTEGER NOT NULL DEFAULT 0) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS pages_by_visit ON pages (last_visit DESC);
         CREATE TABLE IF NOT EXISTS downloads (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, path BLOB NOT NULL,
             size INTEGER NOT NULL, status INTEGER NOT NULL, time INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS icons (host TEXT PRIMARY KEY, png BLOB NOT NULL) WITHOUT ROWID;",
    )?;
    Ok(database)
}

/// Copies what the user had in GoBird, as Globe was called before 0.3.0. GoBird keeps its own.
fn take_over_gobird(directory: &Path) {
    let old = [
        glib::user_data_dir().join("gobird"),
        glib::home_dir().join(".var/app/io.github.fastrizwaan.GoBird/data/gobird"),
    ];
    let Some(old) = old.iter().find(|old| old.join("settings.json").exists() || old.join("history.sqlite").exists()) else { return };
    // Only a complete copy gets the final name.
    let temporary = directory.with_extension("new");
    let _ = fs::remove_dir_all(&temporary);
    if let Err(error) = copy_profile(old, &temporary).and_then(|_| fs::rename(&temporary, directory)) {
        eprintln!("Globe: cannot take over the data of GoBird: {error}");
        let _ = fs::remove_dir_all(&temporary);
    }
}

fn copy_profile(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (name, kind) = (entry.file_name(), entry.file_type()?);
        if kind.is_dir() {
            // The engine makes these again.
            if from.ends_with("engine") && (name == "cache" || name == "runtime") {
                continue;
            }
            copy_profile(&entry.path(), &to.join(name))?;
        } else if kind.is_file() {
            fs::copy(entry.path(), to.join(name))?;
        }
    }
    Ok(())
}

pub fn open() {
    use std::os::unix::fs::PermissionsExt;
    let directory = data_dir();
    if !directory.exists() && std::env::var_os("GLOBE_DATA_DIR").is_none() {
        take_over_gobird(&directory);
    }
    if let Err(error) = fs::create_dir_all(&directory) {
        eprintln!("Globe: cannot create {}: {error}", directory.display());
    }
    let _ = fs::set_permissions(&directory, fs::Permissions::from_mode(0o700));
    let history = open_history(&directory.join("history.sqlite")).unwrap_or_else(|error| {
        eprintln!("Globe: cannot open the history ({error}), so it only lasts until Globe is closed");
        open_history(Path::new(":memory:")).expect("SQLite works in memory")
    });
    let bookmarks = read("bookmarks.json")
        .and_then(|value| Some(value.as_array()?.iter().filter_map(page_from_json).collect()))
        .unwrap_or_default();
    let settings = read("settings.json").filter(Value::is_object).unwrap_or_else(|| json!({}));
    STORE.set(Some(Store { settings, bookmarks, history }));
}

fn with<R>(run: impl FnOnce(&mut Store) -> R) -> R {
    STORE.with_borrow_mut(|store| run(store.as_mut().expect("the store is open")))
}

fn page_from_json(value: &Value) -> Option<Page> {
    Some(Page { url: value["url"].as_str()?.into(), title: value["title"].as_str().unwrap_or("").into() })
}

pub fn text(key: &str) -> Option<String> {
    with(|store| store.settings[key].as_str().map(String::from))
}
pub fn flag(key: &str, default: bool) -> bool {
    with(|store| store.settings[key].as_bool().unwrap_or(default))
}
pub fn number(key: &str, default: i64) -> i64 {
    with(|store| store.settings[key].as_i64().unwrap_or(default))
}
pub fn set(key: &str, value: impl Into<Value>) {
    let value = value.into();
    with(|store| {
        if store.settings[key] != value {
            store.settings[key] = value;
            write("settings.json", &store.settings);
        }
    });
}

pub fn search_engine() -> &'static SearchEngine {
    let name = text("search-engine");
    SEARCH_ENGINES.iter().find(|engine| Some(engine.name) == name.as_deref()).unwrap_or(&SEARCH_ENGINES[0])
}
pub fn search_url(query: &str) -> String {
    search_engine().search(query)
}

pub fn bookmarks() -> Vec<Page> {
    with(|store| store.bookmarks.clone())
}
pub fn is_bookmarked(url: &str) -> bool {
    with(|store| store.bookmarks.iter().any(|page| page.url == url))
}
/// Changes a bookmark where it is in the list.
pub fn change_bookmark(url: &str, changed: Page) {
    with(|store| {
        if changed.url != url {
            store.bookmarks.retain(|page| page.url != changed.url);
        }
        if let Some(page) = store.bookmarks.iter_mut().find(|page| page.url == url) {
            *page = changed;
        }
    });
    save_bookmarks();
}
pub fn set_bookmark(url: &str, title: Option<&str>) {
    with(|store| {
        store.bookmarks.retain(|page| page.url != url);
        if let Some(title) = title {
            store.bookmarks.push(Page { url: url.into(), title: title.into() });
        }
    });
    save_bookmarks();
}
fn save_bookmarks() {
    with(|store| {
        let list = store.bookmarks.iter().map(|page| json!({ "url": page.url, "title": page.title })).collect();
        write("bookmarks.json", &Value::Array(list));
    });
}

fn log<T>(result: rusqlite::Result<T>) -> Option<T> {
    result.inspect_err(|error| eprintln!("Globe: history: {error}")).ok()
}

pub fn visit(url: &str, title: &str) {
    if !url.starts_with("http") {
        return;
    }
    let now = glib::real_time() / 1_000_000;
    with(|store| log(store.history.execute(
        "INSERT INTO pages (url, title, visits, last_visit) VALUES (?1, ?2, 1, ?3)
         ON CONFLICT (url) DO UPDATE SET visits = visits + 1, last_visit = ?3,
             title = CASE WHEN ?2 = '' THEN title ELSE ?2 END",
        params![url, title, now],
    )));
}
pub fn retitle(url: &str, title: &str) {
    with(|store| log(store.history.execute("UPDATE pages SET title = ?2 WHERE url = ?1", params![url, title])));
}

fn query(sql: &str, parameters: impl rusqlite::Params) -> Vec<(Page, i64)> {
    with(|store| {
        let run = || -> rusqlite::Result<Vec<_>> {
            store.history.prepare_cached(sql)?
                .query_map(parameters, |row| Ok((Page { url: row.get(0)?, title: row.get(1)? }, row.get(2)?)))?
                .collect()
        };
        log(run()).unwrap_or_default()
    })
}

/// The pages whose address or title has every word of the text, with the time of the last visit.
pub fn search_history(text: &str, limit: i64) -> Vec<(Page, i64)> {
    let words: Vec<String> = text.split_whitespace()
        .map(|word| format!("%{}%", word.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")))
        .collect();
    let filter: String = (1..=words.len()).map(|i| format!(" AND (url LIKE ?{i} ESCAPE '\\' OR title LIKE ?{i} ESCAPE '\\')")).collect();
    query(&format!("SELECT url, title, last_visit FROM pages WHERE 1{filter} ORDER BY last_visit DESC LIMIT {limit}"), rusqlite::params_from_iter(words))
}
/// The same for the location entry, with the pages that are visited most in front.
pub fn suggest(text: &str, limit: usize) -> Vec<Page> {
    let mut found = search_history(text, 200);
    let ranks: Vec<(Page, i64)> = query("SELECT url, title, visits FROM pages ORDER BY visits DESC LIMIT 500", []);
    let visits = |page: &Page| ranks.iter().find(|other| other.0.url == page.url).map_or(0, |other| other.1);
    found.sort_by_key(|(page, _)| std::cmp::Reverse(visits(page)));
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    let matches = |page: &Page| {
        let haystack = format!("{} {}", page.url, page.title).to_lowercase();
        words.iter().all(|word| haystack.contains(word))
    };
    let mut result: Vec<Page> = bookmarks().into_iter().filter(matches).take(3).collect();
    for (page, _) in found {
        if result.len() >= limit {
            break;
        }
        if !result.iter().any(|other| other.url == page.url) {
            result.push(page);
        }
    }
    result
}
pub fn most_visited(limit: usize) -> Vec<Page> {
    let mut sites = Vec::<Page>::new();
    for (page, _) in query("SELECT url, title, visits FROM pages ORDER BY visits DESC, last_visit DESC LIMIT 200", []) {
        let host = host(&page.url);
        if !sites.iter().any(|other| self::host(&other.url) == host) {
            sites.push(page);
        }
        if sites.len() == limit {
            break;
        }
    }
    sites
}
pub fn forget(url: &str) {
    with(|store| log(store.history.execute("DELETE FROM pages WHERE url = ?1", [url])));
    forget_unused_icons();
}
/// Forgets the pages visited since a time, in seconds.
pub fn forget_since(time: i64) {
    with(|store| log(store.history.execute("DELETE FROM pages WHERE last_visit >= ?1", [time])));
    forget_unused_icons();
}

/// Keeps the icon of a website for the start page, as long as the history has a page of it.
pub fn set_icon(url: &str, png: &[u8]) {
    let host = host(url);
    if url.starts_with("http") && !host.is_empty() {
        with(|store| log(store.history.execute("INSERT OR REPLACE INTO icons (host, png) VALUES (?1, ?2)", params![host, png])));
    }
}
pub fn icon(host: &str) -> Option<Vec<u8>> {
    with(|store| log(store.history.query_row("SELECT png FROM icons WHERE host = ?1", [host], |row| row.get(0)).optional())).flatten()
}
/// An icon says which website was visited, so it goes with the last page of it.
fn forget_unused_icons() {
    let visited: HashSet<String> = query("SELECT url, title, visits FROM pages", []).iter().map(|(page, _)| host(&page.url)).collect();
    with(|store| {
        let run = || -> rusqlite::Result<()> {
            let hosts: Vec<String> = store.history.prepare("SELECT host FROM icons")?.query_map([], |row| row.get(0))?.collect::<Result<_, _>>()?;
            for host in hosts.iter().filter(|host| !visited.contains(*host)) {
                store.history.execute("DELETE FROM icons WHERE host = ?1", [host])?;
            }
            Ok(())
        };
        log(run());
    });
}

/// Remembers how a download ended, in place of how an earlier try did if that is given. Returns the id to give then.
pub fn add_download(earlier: Option<i64>, url: &str, path: &Path, size: i64, status: i64) -> Option<i64> {
    let now = glib::real_time() / 1_000_000;
    with(|store| log(store.history.execute(
        "INSERT OR REPLACE INTO downloads (id, url, path, size, status, time) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![earlier, url, path.as_os_str().as_bytes(), size, status, now],
    )).map(|_| store.history.last_insert_rowid()))
}
/// The downloads whose file name or address has every word of the text, which is in lower case. The latest are first.
pub fn search_downloads(text: &str, limit: usize) -> Vec<Download> {
    let all = with(|store| {
        let run = || -> rusqlite::Result<Vec<_>> {
            store.history.prepare_cached("SELECT id, url, path, size, status, time FROM downloads ORDER BY time DESC, id DESC")?
                .query_map([], |row| Ok(Download {
                    id: row.get(0)?, url: row.get(1)?, path: OsString::from_vec(row.get(2)?).into(), size: row.get(3)?, status: row.get(4)?, time: row.get(5)?,
                }))?
                .collect()
        };
        log(run()).unwrap_or_default()
    });
    let matches = |download: &Download| {
        let name = download.path.file_name().unwrap_or_default().to_string_lossy();
        let haystack = format!("{name} {}", download.url).to_lowercase();
        text.split_whitespace().all(|word| haystack.contains(word))
    };
    all.into_iter().filter(matches).take(limit).collect()
}
pub fn forget_download(id: i64) {
    with(|store| log(store.history.execute("DELETE FROM downloads WHERE id = ?1", [id])));
}
/// Forgets the downloads that ended since a time, in seconds. The files stay.
pub fn forget_downloads_since(time: i64) {
    with(|store| log(store.history.execute("DELETE FROM downloads WHERE time >= ?1", [time])));
}

pub fn host(url: &str) -> String {
    glib::Uri::parse(url, glib::UriFlags::NONE).ok().and_then(|uri| uri.host())
        .map(|host| host.strip_prefix("www.").unwrap_or(&host).to_string())
        .unwrap_or_default()
}

pub fn save_session(windows: &[(Vec<Page>, u32)]) {
    let list = windows.iter().map(|(tabs, selected)| {
        let tabs: Vec<_> = tabs.iter().map(|page| json!({ "url": page.url, "title": page.title })).collect();
        json!({ "tabs": tabs, "selected": selected })
    }).collect();
    write("session.json", &Value::Array(list));
}
pub fn last_session() -> Vec<(Vec<Page>, u32)> {
    let Some(Value::Array(windows)) = read("session.json") else { return Vec::new() };
    windows.iter().filter_map(|window| {
        let tabs: Vec<_> = window["tabs"].as_array()?.iter().filter_map(page_from_json).collect();
        (!tabs.is_empty()).then(|| (tabs, window["selected"].as_u64().unwrap_or(0) as u32))
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_a_profile_without_its_cache() {
        let root = std::env::temp_dir().join(format!("globe-test-{}", std::process::id()));
        let (from, to) = (root.join("gobird"), root.join("globe"));
        for directory in ["engine/cache", "engine/runtime", "engine/data"] {
            fs::create_dir_all(from.join(directory)).unwrap();
            fs::write(from.join(directory).join("file"), directory).unwrap();
        }
        fs::write(from.join("settings.json"), "{}").unwrap();
        copy_profile(&from, &to).unwrap();
        assert_eq!(fs::read_to_string(to.join("settings.json")).unwrap(), "{}");
        assert_eq!(fs::read_to_string(to.join("engine/data/file")).unwrap(), "engine/data");
        assert!(!to.join("engine/cache").exists() && !to.join("engine/runtime").exists());
        assert!(from.join("settings.json").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
