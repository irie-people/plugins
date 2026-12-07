//! Kindling's SQLite database: one file, numbered migrations run at start.
//! Queries are small and local, so they run inline under one lock.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};

use crate::lifecycle;
use crate::model::{
    Deadline, DeadlineKind, Event, Grant, Kind, NewDeadline, NewGrant, OrgType, Profile, Stage,
    Task,
};
use crate::money::Cents;
use crate::scorecard::Scorecard;

#[derive(Debug)]
pub enum Error {
    Sql(rusqlite::Error),
    /// A row that holds what this build can't read.
    Corrupt(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Sql(e) => write!(f, "database: {e}"),
            Error::Corrupt(what) => write!(f, "database holds {what}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Error {
        Error::Sql(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

const MIGRATIONS: [&str; 1] = [r#"
CREATE TABLE profile (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    name TEXT NOT NULL DEFAULT '',
    mission TEXT NOT NULL DEFAULT '',
    org_type TEXT NOT NULL DEFAULT 'nonprofit_501c3',
    state TEXT NOT NULL DEFAULT '',
    budget_cents INTEGER,
    keywords TEXT NOT NULL DEFAULT '',
    categories TEXT NOT NULL DEFAULT '',
    ein TEXT NOT NULL DEFAULT '',
    uei TEXT NOT NULL DEFAULT '',
    sam_expires TEXT,
    fiscal_sponsor TEXT NOT NULL DEFAULT '',
    documents TEXT NOT NULL DEFAULT '',
    updated_at INTEGER NOT NULL DEFAULT 0
);
INSERT INTO profile (id) VALUES (1);

CREATE TABLE grants (
    id INTEGER PRIMARY KEY,
    title TEXT NOT NULL,
    funder TEXT NOT NULL DEFAULT '',
    kind TEXT NOT NULL,
    source TEXT NOT NULL DEFAULT '',
    source_id TEXT NOT NULL DEFAULT '',
    number TEXT NOT NULL DEFAULT '',
    url TEXT NOT NULL DEFAULT '',
    stage TEXT NOT NULL DEFAULT 'prospect',
    ask_cents INTEGER,
    award_cents INTEGER,
    ceiling_cents INTEGER,
    floor_cents INTEGER,
    period_start TEXT,
    period_end TEXT,
    scorecard TEXT NOT NULL DEFAULT '{}',
    notes TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX grants_source ON grants (source, source_id) WHERE source_id != '';

CREATE TABLE deadlines (
    id INTEGER PRIMARY KEY,
    grant_id INTEGER NOT NULL REFERENCES grants (id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    label TEXT NOT NULL DEFAULT '',
    due TEXT NOT NULL,
    done INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX deadlines_due ON deadlines (due);

CREATE TABLE tasks (
    id INTEGER PRIMARY KEY,
    grant_id INTEGER NOT NULL REFERENCES grants (id) ON DELETE CASCADE,
    stage TEXT NOT NULL,
    text TEXT NOT NULL,
    done INTEGER NOT NULL DEFAULT 0,
    position INTEGER NOT NULL
);
CREATE INDEX tasks_grant ON tasks (grant_id, position);

CREATE TABLE events (
    id INTEGER PRIMARY KEY,
    grant_id INTEGER NOT NULL REFERENCES grants (id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    what TEXT NOT NULL
);

CREATE TABLE searches (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    query TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    run_at INTEGER,
    looked_at INTEGER NOT NULL DEFAULT 0,
    problem TEXT NOT NULL DEFAULT ''
);

CREATE TABLE seen (
    search_id INTEGER NOT NULL REFERENCES searches (id) ON DELETE CASCADE,
    opportunity TEXT NOT NULL,
    first_seen INTEGER NOT NULL,
    PRIMARY KEY (search_id, opportunity)
);
"#];

/// A saved search, run now and then to find what is new.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedSearch {
    pub id: i64,
    pub name: String,
    /// The search as a query string, the same as the Find page's address.
    pub query: String,
    pub created_at: i64,
    pub run_at: Option<i64>,
    /// When its results were last looked at.
    pub looked_at: i64,
    /// What went wrong on its last run, or empty.
    pub problem: String,
    /// Opportunities first seen since it was last looked at.
    pub new: i64,
}

/// A grant with what the pipeline shows of it at a glance.
#[derive(Clone, Debug)]
pub struct Card {
    pub grant: Grant,
    /// The soonest deadline not yet done.
    pub next: Option<Deadline>,
    pub tasks_done: i64,
    pub tasks_total: i64,
}

/// A deadline with its grant's title and stage, for lists across grants.
#[derive(Clone, Debug)]
pub struct Due {
    pub deadline: Deadline,
    pub title: String,
    pub stage: Stage,
}

/// Who made a change, for a grant's history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// Someone at Kindling's pages, or a script using its API.
    Person,
    /// An agent, through `kindling mcp`: its changes say so, so the owner
    /// can tell them apart.
    Agent,
}

pub struct Store {
    conn: Mutex<Connection>,
}

/// How long a connection waits for another to finish writing. The server
/// and each agent's `kindling mcp` share the file, each with its own
/// connection.
const BUSY: Duration = Duration::from_secs(5);

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let conn = Connection::open(path)?;
        // Before anything that takes a lock: another process may hold one.
        conn.busy_timeout(BUSY)?;
        wal(&conn)?;
        Store::setup(conn)
    }

    /// A database in memory, for tests.
    pub fn memory() -> Result<Store> {
        Store::setup(Connection::open_in_memory()?)
    }

    fn setup(mut conn: Connection) -> Result<Store> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(BUSY)?;
        let version = user_version(&conn)?;
        for (i, sql) in MIGRATIONS.iter().enumerate() {
            let n = i as i64 + 1;
            if version >= n {
                continue;
            }
            // Two processes opening a new file at once both see it
            // unmigrated: the write lock comes first, then a second look,
            // so each migration runs once.
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if user_version(&tx)? < n {
                tx.execute_batch(sql)?;
                tx.pragma_update(None, "user_version", n)?;
            }
            tx.commit()?;
        }
        Ok(Store {
            conn: Mutex::new(conn),
        })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        // A panic while the lock was held leaves SQLite consistent, so a
        // poisoned lock is still safe to use.
        self.conn.lock().unwrap_or_else(|p| p.into_inner())
    }

    // The profile.

    pub fn profile(&self) -> Result<Profile> {
        let db = self.db();
        db.query_row(
            "SELECT name, mission, org_type, state, budget_cents, keywords, categories, ein, uei,
                    sam_expires, fiscal_sponsor, documents, updated_at
             FROM profile WHERE id = 1",
            [],
            |r| {
                Ok((
                    Profile {
                        name: r.get(0)?,
                        mission: r.get(1)?,
                        org_type: OrgType::Nonprofit501c3,
                        state: r.get(3)?,
                        budget: r.get::<_, Option<i64>>(4)?.map(Cents),
                        keywords: r.get(5)?,
                        categories: split_list(&r.get::<_, String>(6)?),
                        ein: r.get(7)?,
                        uei: r.get(8)?,
                        sam_expires: None,
                        fiscal_sponsor: r.get(10)?,
                        documents: split_list(&r.get::<_, String>(11)?),
                        updated_at: r.get(12)?,
                    },
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(9)?,
                ))
            },
        )
        .map_err(Error::from)
        .and_then(|(mut p, org, sam)| {
            p.org_type = OrgType::parse(&org).ok_or_else(|| corrupt("organization type", &org))?;
            p.sam_expires = date_opt(sam)?;
            Ok(p)
        })
    }

    pub fn save_profile(&self, p: &Profile, now: i64) -> Result<()> {
        self.db().execute(
            "UPDATE profile SET name = ?1, mission = ?2, org_type = ?3, state = ?4,
                budget_cents = ?5, keywords = ?6, categories = ?7, ein = ?8, uei = ?9,
                sam_expires = ?10, fiscal_sponsor = ?11, documents = ?12, updated_at = ?13
             WHERE id = 1",
            params![
                p.name,
                p.mission,
                p.org_type.key(),
                p.state,
                p.budget.map(|c| c.0),
                p.keywords,
                p.categories.join("|"),
                p.ein,
                p.uei,
                p.sam_expires.map(|d| d.to_string()),
                p.fiscal_sponsor,
                p.documents.join("|"),
                now,
            ],
        )?;
        Ok(())
    }

    // Grants.

    /// Puts a grant in the pipeline as a prospect, with its deadlines and
    /// its kind's checklist. A grant already tracked from the same source
    /// is not added again: its id comes back instead.
    pub fn add_grant(&self, g: &NewGrant, by: By, now: i64) -> Result<(i64, bool)> {
        let mut db = self.db();
        if !g.source_id.is_empty() {
            let found: Option<i64> = db
                .query_row(
                    "SELECT id FROM grants WHERE source = ?1 AND source_id = ?2",
                    params![g.source, g.source_id],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(id) = found {
                return Ok((id, false));
            }
        }
        let kind = g.kind.unwrap_or(Kind::Other);
        let tx = db.transaction()?;
        tx.execute(
            "INSERT INTO grants (title, funder, kind, source, source_id, number, url, stage,
                ask_cents, ceiling_cents, floor_cents, notes, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'prospect', ?8, ?9, ?10, ?11, ?12, ?12)",
            params![
                g.title,
                g.funder,
                kind.key(),
                g.source,
                g.source_id,
                g.number,
                g.url,
                g.ask.map(|c| c.0),
                g.ceiling.map(|c| c.0),
                g.floor.map(|c| c.0),
                g.notes,
                now,
            ],
        )?;
        let id = tx.last_insert_rowid();
        for d in &g.deadlines {
            tx.execute(
                "INSERT INTO deadlines (grant_id, kind, label, due) VALUES (?1, ?2, ?3, ?4)",
                params![id, d.kind.key(), d.label, d.due.to_string()],
            )?;
        }
        for (i, (stage, text)) in lifecycle::tasks_for(kind).into_iter().enumerate() {
            tx.execute(
                "INSERT INTO tasks (grant_id, stage, text, position) VALUES (?1, ?2, ?3, ?4)",
                params![id, stage.key(), text, i as i64],
            )?;
        }
        let from = match (by, g.source.is_empty()) {
            (By::Person, true) => "Added by hand".to_string(),
            (By::Person, false) => format!("Tracked from {}", g.source),
            (By::Agent, true) => "An agent added it".to_string(),
            (By::Agent, false) => format!("An agent tracked it from {}", g.source),
        };
        tx.execute(
            "INSERT INTO events (grant_id, at, what) VALUES (?1, ?2, ?3)",
            params![id, now, from],
        )?;
        tx.commit()?;
        Ok((id, true))
    }

    pub fn grant(&self, id: i64) -> Result<Option<Grant>> {
        let db = self.db();
        let row = db
            .query_row(&format!("{GRANT_COLUMNS} WHERE id = ?1"), [id], grant_row)
            .optional()?;
        row.map(GrantRow::into_grant).transpose()
    }

    /// The grant tracked from `source` as `source_id`, if any.
    pub fn grant_from(&self, source: &str, source_id: &str) -> Result<Option<i64>> {
        Ok(self
            .db()
            .query_row(
                "SELECT id FROM grants WHERE source = ?1 AND source_id = ?2",
                params![source, source_id],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Every grant tracked from `source`, by its id there.
    pub fn tracked_ids(&self, source: &str) -> Result<std::collections::HashMap<String, i64>> {
        let db = self.db();
        let mut st = db.prepare("SELECT source_id, id FROM grants WHERE source = ?1")?;
        let rows = st.query_map([source], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn grants(&self) -> Result<Vec<Grant>> {
        let db = self.db();
        let mut st = db.prepare(&format!(
            "{GRANT_COLUMNS} ORDER BY updated_at DESC, id DESC"
        ))?;
        let rows = st.query_map([], grant_row)?;
        rows.map(|r| r.map_err(Error::from).and_then(GrantRow::into_grant))
            .collect()
    }

    /// Every grant with its next deadline and checklist progress.
    pub fn cards(&self) -> Result<Vec<Card>> {
        let grants = self.grants()?;
        let db = self.db();
        let mut next = db.prepare(
            "SELECT id, grant_id, kind, label, due, done FROM deadlines
             WHERE grant_id = ?1 AND done = 0 ORDER BY due, id LIMIT 1",
        )?;
        let mut tasks = db.prepare(
            "SELECT COUNT(*), COALESCE(SUM(done), 0) FROM tasks WHERE grant_id = ?1 AND stage = ?2",
        )?;
        let mut out = Vec::with_capacity(grants.len());
        for g in grants {
            let n = next
                .query_row([g.id], deadline_row)
                .optional()?
                .map(DeadlineRow::into_deadline)
                .transpose()?;
            let (total, done): (i64, i64) =
                tasks.query_row(params![g.id, g.stage.key()], |r| Ok((r.get(0)?, r.get(1)?)))?;
            out.push(Card {
                grant: g,
                next: n,
                tasks_done: done,
                tasks_total: total,
            });
        }
        Ok(out)
    }

    /// Changes what can be typed about a grant.
    pub fn update_grant(&self, g: &Grant, now: i64) -> Result<()> {
        self.db().execute(
            "UPDATE grants SET title = ?2, funder = ?3, kind = ?4, number = ?5, url = ?6,
                ask_cents = ?7, award_cents = ?8, ceiling_cents = ?9, floor_cents = ?10,
                period_start = ?11, period_end = ?12, notes = ?13, updated_at = ?14
             WHERE id = ?1",
            params![
                g.id,
                g.title,
                g.funder,
                g.kind.key(),
                g.number,
                g.url,
                g.ask.map(|c| c.0),
                g.award.map(|c| c.0),
                g.ceiling.map(|c| c.0),
                g.floor.map(|c| c.0),
                g.period_start.map(|d| d.to_string()),
                g.period_end.map(|d| d.to_string()),
                g.notes,
                now,
            ],
        )?;
        Ok(())
    }

    pub fn set_stage(&self, id: i64, stage: Stage, by: By, now: i64) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let old: Option<String> = tx
            .query_row("SELECT stage FROM grants WHERE id = ?1", [id], |r| r.get(0))
            .optional()?;
        let Some(old) = old else {
            return Ok(());
        };
        if old == stage.key() {
            return Ok(());
        }
        tx.execute(
            "UPDATE grants SET stage = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, stage.key(), now],
        )?;
        let from = Stage::parse(&old).map(Stage::title).unwrap_or("?");
        let what = match by {
            By::Person => format!("{from} → {}", stage.title()),
            By::Agent => format!("An agent moved it from {from} to {}", stage.title()),
        };
        tx.execute(
            "INSERT INTO events (grant_id, at, what) VALUES (?1, ?2, ?3)",
            params![id, now, what],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn set_scorecard(&self, id: i64, s: &Scorecard, now: i64) -> Result<()> {
        let json = serde_json::to_string(s).unwrap_or_else(|_| "{}".into());
        self.db().execute(
            "UPDATE grants SET scorecard = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, json, now],
        )?;
        Ok(())
    }

    /// Adds a paragraph to the end of a grant's notes, in one statement so
    /// an edit made meanwhile elsewhere isn't lost. False when there is no
    /// such grant.
    pub fn append_notes(&self, id: i64, text: &str, now: i64) -> Result<bool> {
        let n = self.db().execute(
            "UPDATE grants SET notes = CASE
                    WHEN trim(notes) = '' THEN ?2
                    ELSE rtrim(notes, char(9, 10, 13, 32)) || char(10, 10) || ?2
                END,
                updated_at = ?3
             WHERE id = ?1",
            params![id, text, now],
        )?;
        Ok(n > 0)
    }

    pub fn delete_grant(&self, id: i64) -> Result<()> {
        self.db()
            .execute("DELETE FROM grants WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn log(&self, grant_id: i64, what: &str, now: i64) -> Result<()> {
        self.db().execute(
            "INSERT INTO events (grant_id, at, what) VALUES (?1, ?2, ?3)",
            params![grant_id, now, what],
        )?;
        Ok(())
    }

    pub fn events(&self, grant_id: i64) -> Result<Vec<Event>> {
        let db = self.db();
        let mut st = db
            .prepare("SELECT at, what FROM events WHERE grant_id = ?1 ORDER BY at DESC, id DESC")?;
        let rows = st.query_map([grant_id], |r| {
            Ok(Event {
                at: r.get(0)?,
                what: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // Deadlines.

    pub fn deadlines(&self, grant_id: i64) -> Result<Vec<Deadline>> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT id, grant_id, kind, label, due, done FROM deadlines
             WHERE grant_id = ?1 ORDER BY done, due, id",
        )?;
        let rows = st.query_map([grant_id], deadline_row)?;
        rows.map(|r| r.map_err(Error::from).and_then(DeadlineRow::into_deadline))
            .collect()
    }

    pub fn deadline(&self, id: i64) -> Result<Option<Deadline>> {
        let db = self.db();
        db.query_row(
            "SELECT id, grant_id, kind, label, due, done FROM deadlines WHERE id = ?1",
            [id],
            deadline_row,
        )
        .optional()?
        .map(DeadlineRow::into_deadline)
        .transpose()
    }

    pub fn add_deadline(&self, grant_id: i64, d: &NewDeadline, now: i64) -> Result<i64> {
        let db = self.db();
        db.execute(
            "INSERT INTO deadlines (grant_id, kind, label, due) VALUES (?1, ?2, ?3, ?4)",
            params![grant_id, d.kind.key(), d.label, d.due.to_string()],
        )?;
        let id = db.last_insert_rowid();
        db.execute(
            "UPDATE grants SET updated_at = ?2 WHERE id = ?1",
            params![grant_id, now],
        )?;
        Ok(id)
    }

    pub fn set_deadline_done(&self, id: i64, done: bool) -> Result<()> {
        self.db().execute(
            "UPDATE deadlines SET done = ?2 WHERE id = ?1",
            params![id, done],
        )?;
        Ok(())
    }

    pub fn delete_deadline(&self, id: i64) -> Result<()> {
        self.db()
            .execute("DELETE FROM deadlines WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Deadlines not yet done, due on or before `until`, soonest first,
    /// with those already past at the top. Only grants still open count.
    pub fn upcoming(&self, until: Date) -> Result<Vec<Due>> {
        self.dues(
            "WHERE d.done = 0 AND d.due <= ?1 AND g.stage IN ('prospect', 'qualify', 'loi', 'write', 'submitted', 'awarded')",
            Some(until),
        )
    }

    /// Every deadline not yet done of a grant still open, for the calendar.
    pub fn open_deadlines(&self) -> Result<Vec<Due>> {
        self.dues(
            "WHERE d.done = 0 AND g.stage IN ('prospect', 'qualify', 'loi', 'write', 'submitted', 'awarded')",
            None,
        )
    }

    fn dues(&self, filter: &str, until: Option<Date>) -> Result<Vec<Due>> {
        let db = self.db();
        let sql = format!(
            "SELECT d.id, d.grant_id, d.kind, d.label, d.due, d.done, g.title, g.stage
             FROM deadlines d JOIN grants g ON g.id = d.grant_id {filter}
             ORDER BY d.due, d.id"
        );
        let mut st = db.prepare(&sql)?;
        let map = |r: &Row<'_>| -> rusqlite::Result<(DeadlineRow, String, String)> {
            Ok((deadline_row(r)?, r.get(6)?, r.get(7)?))
        };
        let rows = match until {
            Some(u) => st
                .query_map([u.to_string()], map)?
                .collect::<rusqlite::Result<Vec<_>>>()?,
            None => st
                .query_map([], map)?
                .collect::<rusqlite::Result<Vec<_>>>()?,
        };
        rows.into_iter()
            .map(|(d, title, stage)| {
                Ok(Due {
                    deadline: d.into_deadline()?,
                    title,
                    stage: Stage::parse(&stage).ok_or_else(|| corrupt("stage", &stage))?,
                })
            })
            .collect()
    }

    // Tasks.

    pub fn tasks(&self, grant_id: i64) -> Result<Vec<Task>> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT id, grant_id, stage, text, done FROM tasks WHERE grant_id = ?1 ORDER BY position, id",
        )?;
        let rows = st.query_map([grant_id], task_row)?;
        rows.map(|r| r.map_err(Error::from).and_then(TaskRow::into_task))
            .collect()
    }

    pub fn task(&self, id: i64) -> Result<Option<Task>> {
        self.db()
            .query_row(
                "SELECT id, grant_id, stage, text, done FROM tasks WHERE id = ?1",
                [id],
                task_row,
            )
            .optional()?
            .map(TaskRow::into_task)
            .transpose()
    }

    /// The task, with its grant's id, if it is there.
    pub fn task_grant(&self, id: i64) -> Result<Option<i64>> {
        Ok(self
            .db()
            .query_row("SELECT grant_id FROM tasks WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn add_task(&self, grant_id: i64, stage: Stage, text: &str) -> Result<i64> {
        let db = self.db();
        db.execute(
            "INSERT INTO tasks (grant_id, stage, text, position)
             VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(position), -1) + 1 FROM tasks WHERE grant_id = ?1))",
            params![grant_id, stage.key(), text],
        )?;
        Ok(db.last_insert_rowid())
    }

    pub fn set_task_done(&self, id: i64, done: bool) -> Result<()> {
        self.db().execute(
            "UPDATE tasks SET done = ?2 WHERE id = ?1",
            params![id, done],
        )?;
        Ok(())
    }

    /// Ticks a task, or unticks it. Returns its grant and whether it is now
    /// done, or None when there is no such task.
    pub fn toggle_task(&self, id: i64) -> Result<Option<(i64, bool)>> {
        self.toggle("tasks", id)
    }

    /// Marks a deadline done, or not done.
    pub fn toggle_deadline(&self, id: i64) -> Result<Option<(i64, bool)>> {
        self.toggle("deadlines", id)
    }

    fn toggle(&self, table: &str, id: i64) -> Result<Option<(i64, bool)>> {
        let db = self.db();
        db.execute(
            &format!("UPDATE {table} SET done = NOT done WHERE id = ?1"),
            [id],
        )?;
        Ok(db
            .query_row(
                &format!("SELECT grant_id, done FROM {table} WHERE id = ?1"),
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    // Saved searches.

    pub fn add_search(&self, name: &str, query: &str, now: i64) -> Result<i64> {
        let db = self.db();
        db.execute(
            "INSERT INTO searches (name, query, created_at, looked_at) VALUES (?1, ?2, ?3, ?3)",
            params![name, query, now],
        )?;
        Ok(db.last_insert_rowid())
    }

    pub fn searches(&self) -> Result<Vec<SavedSearch>> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT s.id, s.name, s.query, s.created_at, s.run_at, s.looked_at, s.problem,
                (SELECT COUNT(*) FROM seen WHERE search_id = s.id AND first_seen > s.looked_at)
             FROM searches s ORDER BY s.id",
        )?;
        let rows = st.query_map([], |r| {
            Ok(SavedSearch {
                id: r.get(0)?,
                name: r.get(1)?,
                query: r.get(2)?,
                created_at: r.get(3)?,
                run_at: r.get(4)?,
                looked_at: r.get(5)?,
                problem: r.get(6)?,
                new: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn search(&self, id: i64) -> Result<Option<SavedSearch>> {
        Ok(self.searches()?.into_iter().find(|s| s.id == id))
    }

    pub fn delete_search(&self, id: i64) -> Result<()> {
        self.db()
            .execute("DELETE FROM searches WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Records a run of a search: the opportunities it found, marking the
    /// ones not seen before as new. A first run marks nothing new, since
    /// everything would be. Returns how many were new.
    pub fn record_run(&self, id: i64, found: &[String], now: i64) -> Result<usize> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let first: bool = tx
            .query_row(
                "SELECT run_at IS NULL FROM searches WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(false);
        let seen_at = if first { 0 } else { now };
        let mut new = 0;
        for opp in found {
            new += tx.execute(
                "INSERT OR IGNORE INTO seen (search_id, opportunity, first_seen) VALUES (?1, ?2, ?3)",
                params![id, opp, seen_at],
            )?;
        }
        tx.execute(
            "UPDATE searches SET run_at = ?2, problem = '' WHERE id = ?1",
            params![id, now],
        )?;
        tx.commit()?;
        Ok(if first { 0 } else { new })
    }

    pub fn record_problem(&self, id: i64, problem: &str, now: i64) -> Result<()> {
        self.db().execute(
            "UPDATE searches SET run_at = ?2, problem = ?3 WHERE id = ?1",
            params![id, now, problem],
        )?;
        Ok(())
    }

    /// The opportunities a search first saw after it was last looked at.
    pub fn new_since_look(&self, id: i64) -> Result<std::collections::HashSet<String>> {
        let db = self.db();
        let mut st = db.prepare(
            "SELECT opportunity FROM seen JOIN searches s ON s.id = seen.search_id
             WHERE search_id = ?1 AND first_seen > s.looked_at",
        )?;
        let rows = st.query_map([id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn mark_looked(&self, id: i64, now: i64) -> Result<()> {
        self.db().execute(
            "UPDATE searches SET looked_at = ?2 WHERE id = ?1",
            params![id, now],
        )?;
        Ok(())
    }
}

const GRANT_COLUMNS: &str = "SELECT id, title, funder, kind, source, source_id, number, url, stage,
    ask_cents, award_cents, ceiling_cents, floor_cents, period_start, period_end, scorecard, notes,
    created_at, updated_at FROM grants";

/// A grants row as SQLite holds it, before its words become types.
struct GrantRow {
    grant: Grant,
    kind: String,
    stage: String,
    period: (Option<String>, Option<String>),
    scorecard: String,
}

fn grant_row(r: &Row<'_>) -> rusqlite::Result<GrantRow> {
    Ok(GrantRow {
        grant: Grant {
            id: r.get(0)?,
            title: r.get(1)?,
            funder: r.get(2)?,
            kind: Kind::Other,
            source: r.get(4)?,
            source_id: r.get(5)?,
            number: r.get(6)?,
            url: r.get(7)?,
            stage: Stage::Prospect,
            ask: r.get::<_, Option<i64>>(9)?.map(Cents),
            award: r.get::<_, Option<i64>>(10)?.map(Cents),
            ceiling: r.get::<_, Option<i64>>(11)?.map(Cents),
            floor: r.get::<_, Option<i64>>(12)?.map(Cents),
            period_start: None,
            period_end: None,
            scorecard: Scorecard::default(),
            notes: r.get(16)?,
            created_at: r.get(17)?,
            updated_at: r.get(18)?,
        },
        kind: r.get(3)?,
        stage: r.get(8)?,
        period: (r.get(13)?, r.get(14)?),
        scorecard: r.get(15)?,
    })
}

impl GrantRow {
    fn into_grant(self) -> Result<Grant> {
        let mut g = self.grant;
        g.kind = Kind::parse(&self.kind).ok_or_else(|| corrupt("kind", &self.kind))?;
        g.stage = Stage::parse(&self.stage).ok_or_else(|| corrupt("stage", &self.stage))?;
        g.period_start = date_opt(self.period.0)?;
        g.period_end = date_opt(self.period.1)?;
        g.scorecard = serde_json::from_str(&self.scorecard)
            .map_err(|_| corrupt("scorecard", &self.scorecard))?;
        Ok(g)
    }
}

struct DeadlineRow {
    id: i64,
    grant_id: i64,
    kind: String,
    label: String,
    due: String,
    done: bool,
}

fn deadline_row(r: &Row<'_>) -> rusqlite::Result<DeadlineRow> {
    Ok(DeadlineRow {
        id: r.get(0)?,
        grant_id: r.get(1)?,
        kind: r.get(2)?,
        label: r.get(3)?,
        due: r.get(4)?,
        done: r.get(5)?,
    })
}

impl DeadlineRow {
    fn into_deadline(self) -> Result<Deadline> {
        Ok(Deadline {
            id: self.id,
            grant_id: self.grant_id,
            kind: DeadlineKind::parse(&self.kind)
                .ok_or_else(|| corrupt("deadline kind", &self.kind))?,
            label: self.label,
            due: self.due.parse().map_err(|_| corrupt("date", &self.due))?,
            done: self.done,
        })
    }
}

struct TaskRow {
    task: Task,
    stage: String,
}

fn task_row(r: &Row<'_>) -> rusqlite::Result<TaskRow> {
    Ok(TaskRow {
        task: Task {
            id: r.get(0)?,
            grant_id: r.get(1)?,
            stage: Stage::Prospect,
            text: r.get(3)?,
            done: r.get(4)?,
        },
        stage: r.get(2)?,
    })
}

impl TaskRow {
    fn into_task(self) -> Result<Task> {
        let mut t = self.task;
        t.stage = Stage::parse(&self.stage).ok_or_else(|| corrupt("stage", &self.stage))?;
        Ok(t)
    }
}

/// Puts the file in WAL mode, which lets the app and agents read while one
/// writes. A new file's switch needs the only lock on it, and when two
/// connections would wait for each other SQLite tells one "busy" at once,
/// without waiting: so that one tries again, for as long as it would wait.
fn wal(conn: &Connection) -> Result<()> {
    let start = std::time::Instant::now();
    loop {
        match conn.pragma_update(None, "journal_mode", "WAL") {
            Err(e)
                if e.sqlite_error_code() == Some(rusqlite::ErrorCode::DatabaseBusy)
                    && start.elapsed() < BUSY =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            done => return Ok(done?),
        }
    }
}

fn user_version(conn: &Connection) -> Result<i64> {
    Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
}

fn corrupt(what: &str, value: &str) -> Error {
    Error::Corrupt(format!("a {what} it can't read: {value:?}"))
}

fn date_opt(s: Option<String>) -> Result<Option<Date>> {
    match s {
        None => Ok(None),
        Some(s) if s.is_empty() => Ok(None),
        Some(s) => s.parse().map(Some).map_err(|_| corrupt("date", &s)),
    }
}

fn split_list(s: &str) -> Vec<String> {
    s.split('|')
        .filter(|x| !x.is_empty())
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn grant(title: &str, source_id: &str) -> NewGrant {
        NewGrant {
            title: title.into(),
            funder: "Example Agency".into(),
            kind: Some(Kind::Federal),
            source: "grants.gov".into(),
            source_id: source_id.into(),
            deadlines: vec![NewDeadline {
                kind: DeadlineKind::Application,
                label: String::new(),
                due: date(2026, 12, 15),
            }],
            ..NewGrant::default()
        }
    }

    #[test]
    fn a_new_store_has_an_empty_profile() {
        let s = Store::memory().unwrap();
        let p = s.profile().unwrap();
        assert_eq!(p, Profile::default());
    }

    #[test]
    fn the_profile_keeps_what_was_saved() {
        let s = Store::memory().unwrap();
        let p = Profile {
            name: "Riverbend Youth Arts".into(),
            org_type: OrgType::FiscallySponsored,
            state: "OR".into(),
            budget: Some(Cents::from_dollars(480_000)),
            categories: vec!["AR".into(), "ED".into()],
            sam_expires: Some(date(2027, 3, 1)),
            documents: vec!["determination".into()],
            updated_at: 5,
            ..Profile::default()
        };
        s.save_profile(&p, 5).unwrap();
        assert_eq!(s.profile().unwrap(), p);
    }

    #[test]
    fn a_tracked_grant_gets_its_deadlines_checklist_and_history() {
        let s = Store::memory().unwrap();
        let (id, added) = s
            .add_grant(&grant("Arts in schools", "1001"), By::Person, 10)
            .unwrap();
        assert!(added);
        let g = s.grant(id).unwrap().unwrap();
        assert_eq!(g.stage, Stage::Prospect);
        assert_eq!(g.kind, Kind::Federal);
        assert_eq!(s.deadlines(id).unwrap().len(), 1);
        let tasks = s.tasks(id).unwrap();
        assert!(tasks.iter().any(|t| t.stage == Stage::Qualify));
        assert_eq!(s.events(id).unwrap()[0].what, "Tracked from grants.gov");

        let (again, added) = s
            .add_grant(&grant("Arts in schools", "1001"), By::Person, 11)
            .unwrap();
        assert_eq!((again, added), (id, false));
        assert_eq!(s.grants().unwrap().len(), 1);
        assert_eq!(s.grant_from("grants.gov", "1001").unwrap(), Some(id));
    }

    #[test]
    fn grants_typed_in_by_hand_never_collide() {
        let s = Store::memory().unwrap();
        let mut a = grant("Local fund", "");
        a.source = String::new();
        let (x, _) = s.add_grant(&a, By::Person, 1).unwrap();
        let (y, _) = s.add_grant(&a, By::Person, 2).unwrap();
        assert_ne!(x, y);
    }

    #[test]
    fn stage_changes_are_logged_once() {
        let s = Store::memory().unwrap();
        let (id, _) = s.add_grant(&grant("A", "1"), By::Person, 1).unwrap();
        s.set_stage(id, Stage::Qualify, By::Person, 2).unwrap();
        s.set_stage(id, Stage::Qualify, By::Person, 3).unwrap();
        let ev = s.events(id).unwrap();
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[0].what, "Prospect → Go / no-go");
        assert_eq!(s.grant(id).unwrap().unwrap().updated_at, 2);
    }

    #[test]
    fn an_agents_changes_say_so() {
        let s = Store::memory().unwrap();
        let (id, _) = s.add_grant(&grant("A", "1"), By::Agent, 1).unwrap();
        s.set_stage(id, Stage::Write, By::Agent, 2).unwrap();
        let ev = s.events(id).unwrap();
        assert_eq!(ev[0].what, "An agent moved it from Prospect to Writing");
        assert_eq!(ev[1].what, "An agent tracked it from grants.gov");
        let mut by_hand = grant("B", "");
        by_hand.source = String::new();
        let (b, _) = s.add_grant(&by_hand, By::Agent, 3).unwrap();
        assert_eq!(s.events(b).unwrap()[0].what, "An agent added it");
    }

    #[test]
    fn notes_grow_by_paragraphs() {
        let s = Store::memory().unwrap();
        let (id, _) = s.add_grant(&grant("A", "1"), By::Person, 1).unwrap();
        assert!(s.append_notes(id, "First.", 2).unwrap());
        assert_eq!(s.grant(id).unwrap().unwrap().notes, "First.");
        assert!(s.append_notes(id, "Second.", 3).unwrap());
        let g = s.grant(id).unwrap().unwrap();
        assert_eq!(g.notes, "First.\n\nSecond.");
        assert_eq!(g.updated_at, 3);
        assert!(!s.append_notes(99, "Nowhere.", 4).unwrap());
    }

    #[test]
    fn a_task_by_its_id() {
        let s = Store::memory().unwrap();
        let (id, _) = s.add_grant(&grant("A", "1"), By::Person, 1).unwrap();
        let first = s.tasks(id).unwrap().remove(0);
        assert_eq!(s.task(first.id).unwrap(), Some(first.clone()));
        assert_eq!(s.task(-1).unwrap(), None);
    }

    #[test]
    fn processes_opening_a_new_file_at_once_all_get_in() {
        // The server and agents' `kindling mcp` may all open the file
        // first at the same moment; each migration must run once. The race
        // is a matter of timing, so it gets several tries.
        let dir = std::env::temp_dir().join(format!(
            "kindling-open-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        for round in 0..10 {
            let path = dir.join(format!("k{round}.db"));
            let start = std::sync::Arc::new(std::sync::Barrier::new(8));
            let opens: Vec<_> = (0..8)
                .map(|_| {
                    let (path, start) = (path.clone(), start.clone());
                    std::thread::spawn(move || {
                        start.wait();
                        Store::open(&path).map(|_| ()).map_err(|e| e.to_string())
                    })
                })
                .collect();
            for o in opens {
                assert_eq!(o.join().unwrap(), Ok(()), "round {round}");
            }
            let s = Store::open(&path).unwrap();
            assert_eq!(user_version(&s.db()).unwrap(), MIGRATIONS.len() as i64);
            assert_eq!(s.profile().unwrap(), Profile::default());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn upcoming_lists_open_grants_soonest_first() {
        let s = Store::memory().unwrap();
        let (a, _) = s.add_grant(&grant("A", "1"), By::Person, 1).unwrap();
        let (b, _) = s.add_grant(&grant("B", "2"), By::Person, 1).unwrap();
        s.add_deadline(
            b,
            &NewDeadline {
                kind: DeadlineKind::Loi,
                label: String::new(),
                due: date(2026, 11, 20),
            },
            2,
        )
        .unwrap();
        let up = s.upcoming(date(2026, 12, 31)).unwrap();
        assert_eq!(
            up.iter().map(|d| d.title.as_str()).collect::<Vec<_>>(),
            ["B", "A", "B"]
        );
        s.set_stage(a, Stage::Passed, By::Person, 3).unwrap();
        assert_eq!(s.upcoming(date(2026, 12, 31)).unwrap().len(), 2);
        assert_eq!(s.upcoming(date(2026, 11, 30)).unwrap().len(), 1);
        let first = s.upcoming(date(2026, 11, 30)).unwrap()[0].deadline.id;
        s.set_deadline_done(first, true).unwrap();
        assert!(s.upcoming(date(2026, 11, 30)).unwrap().is_empty());
    }

    #[test]
    fn cards_carry_the_next_deadline_and_stage_progress() {
        let s = Store::memory().unwrap();
        let (id, _) = s.add_grant(&grant("A", "1"), By::Person, 1).unwrap();
        let cards = s.cards().unwrap();
        assert_eq!(cards[0].next.as_ref().unwrap().due, date(2026, 12, 15));
        assert!(cards[0].tasks_total > 0);
        let t = s
            .tasks(id)
            .unwrap()
            .into_iter()
            .find(|t| t.stage == Stage::Prospect)
            .unwrap();
        s.set_task_done(t.id, true).unwrap();
        assert_eq!(s.cards().unwrap()[0].tasks_done, 1);
        s.delete_grant(id).unwrap();
        assert!(s.cards().unwrap().is_empty());
        assert!(s.tasks(id).unwrap().is_empty());
    }

    #[test]
    fn a_search_counts_what_is_new_since_the_last_look() {
        let s = Store::memory().unwrap();
        let id = s.add_search("Arts", "keyword=arts", 100).unwrap();
        let ids = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(s.record_run(id, &ids(&["1", "2"]), 200).unwrap(), 0);
        assert_eq!(s.search(id).unwrap().unwrap().new, 0);
        assert_eq!(s.record_run(id, &ids(&["1", "2", "3"]), 300).unwrap(), 1);
        assert_eq!(s.search(id).unwrap().unwrap().new, 1);
        assert_eq!(
            s.new_since_look(id)
                .unwrap()
                .into_iter()
                .collect::<Vec<_>>(),
            ["3"]
        );
        s.mark_looked(id, 400).unwrap();
        assert_eq!(s.search(id).unwrap().unwrap().new, 0);
        s.record_problem(id, "Grants.gov didn't answer", 500)
            .unwrap();
        assert_eq!(
            s.search(id).unwrap().unwrap().problem,
            "Grants.gov didn't answer"
        );
        s.delete_search(id).unwrap();
        assert!(s.searches().unwrap().is_empty());
    }
}
