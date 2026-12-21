//! Windows 29716 search-cache verification for a single profile.
//! No process enumeration, hooks, service settings, background privilege or network access.
use std::ffi::{CString, c_char, c_int, c_void};
use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Component, Path, PathBuf};
use std::ptr::{null, null_mut};

pub(super) const VISIBILITY: &str = include_str!("visibility.txt");
const SCHEMA: &str = include_str!("schema.tsv");
const IDS: &str = include_str!("ids.txt");
type Raw = *mut c_void;
type Result<T> = std::result::Result<T, Fault>;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fault {
    Path,
    Policy,
    NoFile,
    Io(std::io::ErrorKind),
    Encoding(usize),
    Sql(i32),
    Size,
    Type,
    Schema,
    Content,
    Verify,
    Backup,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Inspect,
    DryRun,
    Apply,
    Restore,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Counts {
    pub(super) total: [usize; 3],
    pub(super) targets: [usize; 3],
    pub(super) changed: bool,
}
#[link(name = "winsqlite3", kind = "raw-dylib")]
// SAFETY: The system winsqlite3 exports use SQLite's C ABI. Handles stay opaque and are owned by Db or Stmt.
unsafe extern "C" {
    fn sqlite3_open_v2(
        path: *const c_char,
        db: *mut Raw,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_close(db: Raw) -> c_int;
    fn sqlite3_limit(db: Raw, category: c_int, new: c_int) -> c_int;
    fn sqlite3_busy_timeout(db: Raw, ms: c_int) -> c_int;
    fn sqlite3_prepare_v2(
        db: Raw,
        sql: *const c_char,
        n: c_int,
        ptr: *mut Raw,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_step(stmt: Raw) -> c_int;
    fn sqlite3_column_type(stmt: Raw, n: c_int) -> c_int;
    fn sqlite3_column_count(stmt: Raw) -> c_int;
    fn sqlite3_column_text(stmt: Raw, n: c_int) -> *const u8;
    fn sqlite3_column_bytes(stmt: Raw, n: c_int) -> c_int;
    fn sqlite3_finalize(stmt: Raw) -> c_int;
}
#[link(name = "kernel32")]
// SAFETY: The Win32 declaration uses a pointer-sized HANDLE and the 13 DWORD BY_HANDLE_FILE_INFORMATION layout.
unsafe extern "system" {
    fn GetFileInformationByHandle(h: Raw, info: *mut [u32; 13]) -> i32;
}
pub(super) struct Pins(Vec<File>);
pub(super) fn pin_file(p: &Path) -> Result<Pins> {
    let mut pins = Pins(Vec::new());
    pins.path(p, Leaf::File)?;
    Ok(pins)
}
pub(super) fn pin_folder(p: &Path) -> Result<Pins> {
    let mut pins = Pins(Vec::new());
    pins.path(p, Leaf::Directory)?;
    Ok(pins)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leaf {
    File,
    Directory,
}
impl Pins {
    fn path(&mut self, path: &Path, kind: Leaf) -> Result<()> {
        if path.as_os_str().is_empty() || !path.is_absolute() {
            return Err(Fault::Path);
        }
        let mut item = PathBuf::new();
        let parts = path.components().collect::<Vec<_>>();
        for (i, c) in parts.iter().enumerate() {
            match c {
                Component::Prefix(prefix)
                    if matches!(prefix.kind(), std::path::Prefix::Disk(_)) =>
                {
                    item.push(c.as_os_str());
                }
                Component::RootDir => item.push(c.as_os_str()),
                Component::Normal(name) => {
                    let u = name.to_str().ok_or(Fault::Path)?;
                    if u.contains(':') || u.ends_with([' ', '.']) {
                        return Err(Fault::Path);
                    }
                    item.push(name);
                    let f = OpenOptions::new()
                        .access_mode(0x80)
                        .share_mode(3)
                        .custom_flags(0x0200_0000 | 0x0020_0000)
                        .open(&item)
                        .map_err(|e| {
                            if e.kind() == std::io::ErrorKind::NotFound {
                                Fault::NoFile
                            } else {
                                Fault::Path
                            }
                        })?;
                    let m = f.metadata().map_err(|err| Fault::Io(err.kind()))?;
                    let leaf = kind == Leaf::File && i + 1 == parts.len();
                    if (m.file_attributes() & 0x400) != 0
                        || leaf != m.is_file()
                        || (!leaf && !m.is_dir())
                    {
                        return Err(Fault::Path);
                    }
                    if leaf {
                        // BY_HANDLE_FILE_INFORMATION DWORD 10 is nNumberOfLinks.
                        let mut info = [0u32; 13];
                        // SAFETY: f is still open, and info has the size and alignment of BY_HANDLE_FILE_INFORMATION.
                        if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &raw mut info) }
                            == 0
                            || info[10] != 1
                        {
                            return Err(Fault::Path);
                        }
                        if m.len() > 16 * 1024 * 1024 {
                            return Err(Fault::Size);
                        }
                    }
                    self.0.push(f);
                }
                _ => return Err(Fault::Path),
            }
        }
        if item != path {
            return Err(Fault::Path);
        }
        Ok(())
    }
    fn before_sqlite(path: &Path) -> Result<Self> {
        let mut pins = Self(vec![]);
        if path.file_name().and_then(|n| n.to_str()) != Some("settings.db") {
            return Err(Fault::Path);
        }
        pins.path(path, Leaf::File)?;
        for suffix in ["-wal", "-shm", "-journal"] {
            let sib = path.with_file_name(format!("settings.db{suffix}"));
            match std::fs::symlink_metadata(&sib) {
                Ok(m) if m.is_file() && m.file_attributes() & 0x400 == 0 => {
                    let mut check = Self(vec![]);
                    check.path(&sib, Leaf::File)?;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                _ => return Err(Fault::Path),
            }
        }
        Ok(pins)
    }
}

fn ok(rc: i32) -> Result<()> {
    if rc == 0 { Ok(()) } else { Err(Fault::Sql(rc)) }
}
struct Db(Raw);
impl Drop for Db {
    fn drop(&mut self) {
        // SAFETY: Db owns this connection. All statements are finalized in visit before its borrow ends.
        unsafe {
            sqlite3_close(self.0);
        }
    }
}
struct Stmt(Raw);
impl Drop for Stmt {
    fn drop(&mut self) {
        // SAFETY: Stmt exclusively owns the prepared statement. SQLite also accepts a null statement here.
        unsafe {
            sqlite3_finalize(self.0);
        }
    }
}
impl Db {
    fn open(path: &Path, action: Action) -> Result<Self> {
        let name = CString::new(path.to_str().ok_or(Fault::Path)?)
            .map_err(|err| Fault::Encoding(err.nul_position()))?;
        let mut raw = null_mut();
        // Never create the personal database, never enable URI filenames or extension loading.
        // SAFETY: name is a live nul-terminated buffer, raw is writable, and null selects the default VFS.
        let rc = unsafe {
            sqlite3_open_v2(
                name.as_ptr(),
                &raw mut raw,
                (if action == Action::Inspect { 1 } else { 2 }) | 0x0004_0000,
                null(),
            )
        };
        if raw.is_null() {
            return Err(Fault::Sql(rc));
        }
        let db = Self(raw);
        ok(rc)?;
        // SAFETY: The successful open returned a live connection. These numeric limits require no pointers.
        ok(unsafe { sqlite3_busy_timeout(raw, 35) })?;
        for (code, limit) in [(0, 262144), (1, 65536), (2, 64), (3, 64), (7, 0)] {
            // SAFETY: raw is the same connection retained by db. The limit identifiers and values are integers.
            unsafe {
                sqlite3_limit(raw, code, limit);
            }
        }
        db.run("PRAGMA trusted_schema=OFF")?;
        db.run("PRAGMA temp_store=MEMORY")?;
        db.one("PRAGMA trusted_schema", "0")?;
        Ok(db)
    }
    fn visit(&self, sql: &str, mut row: impl FnMut(&[String]) -> Result<()>) -> Result<()> {
        let input = CString::new(sql).map_err(|err| Fault::Encoding(err.nul_position()))?;
        let mut raw = null_mut();
        let mut tail = null();
        // SAFETY: The borrowed connection and terminated input outlive prepare and the subsequent tail check.
        ok(unsafe { sqlite3_prepare_v2(self.0, input.as_ptr(), -1, &raw mut raw, &raw mut tail) })?;
        let stmt = Stmt(raw);
        // SAFETY: On success SQLite points tail into input, up to and including its nul terminator.
        if stmt.0.is_null() || tail.is_null() || unsafe { *tail } != 0 {
            return Err(Fault::Schema);
        }
        // SAFETY: A non-null prepared statement remains owned by stmt throughout column inspection.
        let columns = unsafe { sqlite3_column_count(stmt.0) };
        if !(0..=16).contains(&columns) {
            return Err(Fault::Size);
        }
        let mut total = 0;
        for _ in 0..=65000 {
            // SAFETY: The statement and its connection are live. No column pointer escapes the preceding iteration.
            match unsafe { sqlite3_step(stmt.0) } {
                101 => return Ok(()),
                100 => {
                    let mut values = Vec::with_capacity(columns as usize);
                    for n in 0..columns {
                        // SAFETY: SQLITE_ROW was returned and n is smaller than sqlite3_column_count for this statement.
                        let kind = unsafe { sqlite3_column_type(stmt.0, n) };
                        if kind != 1 && kind != 3 {
                            return Err(Fault::Type);
                        }
                        // SAFETY: This INTEGER or TEXT column is in bounds. The buffer stays borrowed from the current row.
                        let s = unsafe { sqlite3_column_text(stmt.0, n) };
                        // SAFETY: The matching UTF-8 conversion was requested first. The byte count excludes the terminator.
                        let len = unsafe { sqlite3_column_bytes(stmt.0, n) };
                        if s.is_null() || !(0..=32768).contains(&len) {
                            return Err(Fault::Size);
                        }
                        total += len;
                        if total > 8 * 1024 * 1024 {
                            return Err(Fault::Size);
                        }
                        // SAFETY: Non-null UTF-8 output and its checked byte count are copied before any further SQLite call.
                        let bytes = unsafe { std::slice::from_raw_parts(s, len as usize) };
                        if bytes.contains(&0) {
                            return Err(Fault::Type);
                        }
                        values.push(
                            std::str::from_utf8(bytes)
                                .map_err(|err| Fault::Encoding(err.valid_up_to()))?
                                .to_owned(),
                        );
                    }
                    row(&values)?;
                }
                rc => return Err(Fault::Sql(rc)),
            }
        }
        Err(Fault::Size)
    }
    fn run(&self, sql: &str) -> Result<()> {
        self.visit(sql, |_| Err(Fault::Type))
    }
    fn one(&self, sql: &str, expected: &str) -> Result<()> {
        let mut seen = false;
        self.visit(sql, |v| {
            if seen || v.len() != 1 || v[0] != expected {
                return Err(Fault::Verify);
            }
            seen = true;
            Ok(())
        })?;
        if seen { Ok(()) } else { Err(Fault::Verify) }
    }
    fn contract(&self) -> Result<()> {
        let mut schema = Vec::new();
        self.visit(
            "SELECT type,name,tbl_name,coalesce(sql,'') FROM sqlite_master ORDER BY name",
            |v| {
                schema.push(v.join("|"));
                Ok(())
            },
        )?;
        if schema.join("\n") != SCHEMA.trim_end() {
            return Err(Fault::Schema);
        }
        self.one("PRAGMA user_version", "0")?;
        self.one("PRAGMA application_id", "0")?;
        self.one("SELECT count(*) FROM metadata WHERE name='version' AND value=2 AND typeof(value)='integer'","1")?;
        self.one("SELECT count(*) FROM metadata WHERE name='language' AND value='zh-CN'","1")?;
        self.one(
            "SELECT count(*) FROM metadata WHERE name='revision' AND length(value)=38",
            "1",
        )?;
        self.one("SELECT count(*) FROM metadata", "6")?;
        self.one("PRAGMA quick_check(1)", "ok")
    }
}

// Constant table and column names. Every mutable query is restricted to the tested identifiers.
const TABLES: [(&str, &str, &str); 3] = [
    ("settings", "id", "displayName"),
    ("synonyms", "settingid", "synonym"),
    ("derivedsynonyms", "id", "keyword"),
];
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    seq: i64,
    key: String,
    penalty: i64,
    rank: i64,
    value_hex: String,
}
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Backup {
    meta: Vec<Vec<String>>,
    rows: [Vec<Row>; 3],
}
struct Snapshot {
    kept: [Vec<Row>; 3],
    selected: Backup,
}
fn number(s: &str) -> Result<i64> {
    let Ok(v) = s.parse::<i64>() else {
        return Err(Fault::Type);
    };
    if v.to_string() != s {
        return Err(Fault::Type);
    }
    Ok(v)
}
fn known(id: &str) -> bool {
    static KEYS: std::sync::OnceLock<std::collections::BTreeSet<&'static str>> =
        std::sync::OnceLock::new();
    KEYS.get_or_init(|| IDS.lines().collect()).contains(id)
}
fn ids_sql() -> Result<String> {
    let ids = IDS.lines().collect::<Vec<_>>();
    if ids.len() != 137
        || ids
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != ids.len()
        || ids.iter().any(|id| {
            id.is_empty()
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-{}".contains(&b))
        })
    {
        return Err(Fault::Content);
    }
    Ok(format!("('{}')", ids.join("','")))
}
fn valid_hex(value: &str) -> bool {
    value.len() <= 32768
        && value.len().is_multiple_of(2)
        && value
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase())
}
fn read_snapshot(db: &Db) -> Result<Snapshot> {
    let mut snap = Snapshot {
        kept: Default::default(),
        selected: Backup {
            meta: Vec::new(),
            rows: Default::default(),
        },
    };
    db.visit(
        "SELECT rowid,hex(name),typeof(value),hex(value) FROM metadata ORDER BY rowid",
        |v| {
            snap.selected.meta.push(v.to_vec());
            Ok(())
        },
    )?;
    for (k, (table, key, text)) in TABLES.iter().enumerate() {
        let penalty = if k == 0 { "0" } else { "penalty" };
        let sql = format!(
            "SELECT rowid,{key},{penalty},settingrank,hex({text}),typeof({key}),typeof({penalty}),typeof(settingrank),typeof({text}) FROM {table} ORDER BY rowid"
        );
        db.visit(&sql, |cols| {
            if cols.len() != 9
                || cols[5..] != ["text", "integer", "integer", "text"]
                || !valid_hex(&cols[4])
            {
                return Err(Fault::Type);
            }
            let row = Row {
                seq: number(&cols[0])?,
                key: cols[1].clone(),
                penalty: number(&cols[2])?,
                rank: number(&cols[3])?,
                value_hex: cols[4].clone(),
            };
            if row.seq <= 0 || row.key.len() > 1024 {
                return Err(Fault::Type);
            }
            let group = if known(&row.key) {
                &mut snap.selected.rows[k]
            } else {
                &mut snap.kept[k]
            };
            group.push(row);
            Ok(())
        })?;
        if snap.kept[k].is_empty() || snap.selected.rows[k].len() > 800 {
            return Err(Fault::Content);
        }
    }
    if snap.kept[0].len() < 300
        || ["AAA_SystemSettings_Language_Add_Profile_Language_Dialog-2",
            "AAA_SystemSettings_Language_Installed_Profiles_Collection",
            "AAA_SystemSettings_Language_CHSPinyinIME_Link"]
            .iter().any(|key| !snap.kept[0].iter().any(|r| r.key == *key))
    {
        return Err(Fault::Content);
    }
    Ok(snap)
}
impl Snapshot {
    fn counts(&self) -> Counts {
        Counts {
            total: std::array::from_fn(|i| self.kept[i].len() + self.selected.rows[i].len()),
            targets: std::array::from_fn(|i| self.selected.rows[i].len()),
            changed: false,
        }
    }
}
impl Backup {
    pub(super) fn filename(&self) -> Result<String> {
        let field = |name: &str| -> Result<&str> {
            let mut key = String::with_capacity(name.len() * 2);
            for b in name.bytes() {
                if write!(&mut key, "{b:02X}").is_err() {
                    return Err(Fault::Backup);
                }
            }
            let row = self
                .meta
                .iter()
                .find(|row| row.len() == 4 && row[1] == key && row[2] == "text")
                .ok_or(Fault::Backup)?;
            if !valid_hex(&row[3]) {
                return Err(Fault::Backup);
            }
            Ok(&row[3])
        };
        let rev = field("revision")?;
        let lang = field("language")?;
        if rev.len() != 76 || lang.len() != 10 {
            return Err(Fault::Backup);
        }
        Ok(format!("r4-{rev}-{lang}.bin"))
    }
    fn check(&self) -> Result<()> {
        let mut ids = std::collections::BTreeSet::new();
        for (i, rows) in self.rows.iter().enumerate() {
            if rows.len() != HIDDEN[i] {
                return Err(Fault::Backup);
            }
            let mut previous = 0;
            for row in rows {
                if !known(&row.key) || !valid_hex(&row.value_hex) || row.seq <= previous {
                    return Err(Fault::Backup);
                }
                if i == 0 && (!ids.insert(row.key.as_str()) || row.penalty != 0) {
                    return Err(Fault::Backup);
                }
                previous = row.seq;
            }
        }
        // 104 exact keys in the Chinese client, then 33 conditional identifiers.
        if IDS.lines().take(104).any(|key| !ids.contains(key)) {
            return Err(Fault::Backup);
        }
        Ok(())
    }
    pub(super) fn encode(&self) -> Result<Vec<u8>> {
        self.check()?;
        let mut text = String::from("S2C-29716.1001-search-v4\n");
        for m in &self.meta {
            text.push_str(&m.join("\t"));
            text.push('\n');
        }
        for (i, rows) in self.rows.iter().enumerate() {
            for row in rows {
                if writeln!(
                    &mut text,
                    "{}\t{}\t{}\t{}\t{}\t{}",
                    i, row.seq, row.key, row.penalty, row.rank, row.value_hex
                )
                .is_err()
                {
                    return Err(Fault::Backup);
                }
            }
        }
        if text.len() > 1024 * 1024 {
            return Err(Fault::Size);
        }
        Ok(text.into_bytes())
    }
    pub(super) fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 1024 * 1024 {
            return Err(Fault::Size);
        }
        let mut lines = std::str::from_utf8(bytes)
            .map_err(|err| Fault::Encoding(err.valid_up_to()))?
            .lines();
        if lines.next() != Some("S2C-29716.1001-search-v4") {
            return Err(Fault::Backup);
        }
        let mut result = Self {
            meta: vec![],
            rows: Default::default(),
        };
        for _ in 0..6 {
            let m = lines
                .next()
                .ok_or(Fault::Backup)?
                .split('\t')
                .map(str::to_owned)
                .collect::<Vec<_>>();
            if m.len() != 4 {
                return Err(Fault::Backup);
            }
            result.meta.push(m);
        }
        for line in lines {
            let f = line.split('\t').collect::<Vec<_>>();
            if f.len() != 6 {
                return Err(Fault::Backup);
            }
            let table = number(f[0])?;
            let rows = result.rows.get_mut(table as usize).ok_or(Fault::Backup)?;
            rows.push(Row {
                seq: number(f[1])?,
                key: f[2].to_owned(),
                penalty: number(f[3])?,
                rank: number(f[4])?,
                value_hex: f[5].to_owned(),
            });
        }
        result.check()?;
        if result.encode()? != bytes {
            return Err(Fault::Backup);
        }
        Ok(result)
    }
    fn restore(&self, db: &Db) -> Result<()> {
        self.check()?;
        for (i, (table, key, value)) in TABLES.iter().enumerate() {
            for row in &self.rows[i] {
                // key is a member of IDS. Numeric values are parsed i64, the only text payload is strict hex.
                let (col, penalty) = if i == 0 {
                    (String::new(), String::new())
                } else {
                    (",penalty".into(), format!(",{}", row.penalty))
                };
                db.run(&format!("INSERT INTO {table}(rowid,{key}{col},settingrank,{value}) VALUES({},'{}'{penalty},{},CAST(X'{}' AS TEXT))",
                                row.seq,row.key,row.rank,row.value_hex))?;
            }
        }
        Ok(())
    }
}
const FULL: [usize;3] = [1100,886,6207];
const HIDDEN: [usize;3] = [104,81,511];
const CLEAN: [usize;3] = [996,805,5696];
pub(super) const REBUILT: [usize;3] = [996,886,6207];
pub(super) const TERMS: [usize;3] = [0,81,511];

fn complete_image(snap:&Snapshot) -> bool {
    let c=snap.counts();
    if c.total != FULL || c.targets != HIDDEN { return false; }
    (0..3).all(|k| {
        let mut ordinals:Vec<_>=snap.kept[k].iter().chain(&snap.selected.rows[k]).map(|x|x.seq).collect();
        ordinals.sort_unstable();
        ordinals.into_iter().eq(1_i64..=FULL[k] as i64)
    })
}

pub(super) fn examine(
    path: &Path,
    policy: &str,
    action: Action,
    previous: Option<&Backup>,
    mut save: impl FnMut(&Backup) -> Result<()>,
) -> Result<Counts> {
    if (action == Action::Restore && !policy.is_empty())
        || (action != Action::Restore && policy != VISIBILITY)
    {
        return Err(Fault::Policy);
    }
    let condition = ids_sql()?;
    let _pins = Pins::before_sqlite(path)?;
    let writable = action != Action::Inspect;
    let db = Db::open(path, action)?;
    db.run(if writable { "BEGIN IMMEDIATE" } else { "BEGIN" })?;
    // Drop closes/rolls back this private connection on any early exit. No DDL is issued.
    db.contract()?;
    let before = read_snapshot(&db)?;
    let mut counts = before.counts();
    if action == Action::Inspect {
        db.run("ROLLBACK")?;
        return Ok(counts);
    }
    if action == Action::Restore {
        let b = previous.ok_or(Fault::Backup)?;
        b.check()?;
        if b.meta != before.selected.meta || counts.targets != [0; 3] || counts.total != CLEAN {
            return Err(Fault::Backup);
        }
        b.restore(&db)?;
    } else {
        if counts.targets == [0; 3] {
            if counts.total != CLEAN {return Err(Fault::Content);}
            db.run("ROLLBACK")?;
            return Ok(counts);
        }
        if !complete_image(&before) { return Err(Fault::Content); }
        before.selected.check()?;
        if action == Action::Apply {
            save(&before.selected)?;
        }
        for (table, key, _) in TABLES.iter().rev() {
            db.run(&format!("DELETE FROM {table} WHERE {key} IN {condition}"))?;
        }
    }
    let after = read_snapshot(&db)?;
    if before.kept != after.kept
        || before.selected.meta != after.selected.meta
        || (action == Action::Restore && (previous != Some(&after.selected) || !complete_image(&after)))
        || (action != Action::Restore && (after.counts().targets != [0; 3] || after.counts().total != CLEAN))
    {
        return Err(Fault::Verify);
    }
    db.contract()?;
    if action == Action::DryRun {
        db.run("ROLLBACK")?;
    } else {
        db.run("COMMIT")?;
        counts.changed = true;
    }
    Ok(counts)
}

// Windows can rebuild the two synonym tables while the hidden primary rows
// remain absent. Only reapply a previously reversible change. The profile
// loader supplies the user's sealed backup. Never save a partial replacement.
pub(super) fn repair_rebuilt_terms(
    path: &Path,
    mut load: impl FnMut(&str) -> Result<Backup>,
    mut allowed: impl FnMut() -> Result<()>,
) -> Result<Counts> {
    allowed()?;
    let condition = ids_sql()?;
    let _pins = Pins::before_sqlite(path)?;
    let db = Db::open(path, Action::Apply)?;
    db.run("BEGIN IMMEDIATE")?;
    db.contract()?;
    db.one(
        "SELECT count(*) FROM metadata WHERE name='language' AND value='zh-CN'",
        "1",
    )?;
    let before = read_snapshot(&db)?;
    let mut counts = before.counts();
    if counts.total != REBUILT || counts.targets != TERMS {
        return Err(Fault::Content);
    }
    let name = before.selected.filename()?;
    let previous = load(&name)?;
    previous.check()?;
    if previous.meta != before.selected.meta
        || previous.rows[1..] != before.selected.rows[1..]
        || previous.rows[0].len() != HIDDEN[0]
        || previous.filename()? != name
    {
        return Err(Fault::Backup);
    }
    // Reject collisions with reassigned primary row numbers, including gaps.
    let mut ordinal: Vec<_> = before.kept[0]
        .iter()
        .chain(&previous.rows[0])
        .map(|row| row.seq)
        .collect();
    ordinal.sort_unstable();
    if ordinal.into_iter().ne(1_i64..=1100) {
        return Err(Fault::Backup);
    }
    allowed()?;
    for (table, key, _) in TABLES[1..].iter().rev() {
        db.run(&format!("DELETE FROM {table} WHERE {key} IN {condition}"))?;
    }
    // Prove a full undo in this same private transaction before committing.
    db.run("SAVEPOINT verify_recovery")?;
    previous.restore(&db)?;
    let restored = read_snapshot(&db)?;
    if restored.kept != before.kept || restored.selected != previous || !complete_image(&restored) {
        return Err(Fault::Verify);
    }
    db.run("ROLLBACK TO verify_recovery")?;
    db.run("RELEASE verify_recovery")?;
    let after = read_snapshot(&db)?;
    if after.kept != before.kept
        || after.selected.meta != before.selected.meta
        || after.counts().targets != [0; 3]
        || after.counts().total != CLEAN
    {
        return Err(Fault::Verify);
    }
    db.contract()?;
    allowed()?;
    db.run("COMMIT")?;
    counts.changed = true;
    Ok(counts)
}
