use crate::model::*;
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use uuid::Uuid;

pub struct Store {
    pub connection: Connection,
    pub root: PathBuf,
}

const MESSAGE_FIELDS: &str = "id,peer,outgoing,text,time,delivery,file,transfer,progress,reply";

fn message(row: &rusqlite::Row<'_>) -> rusqlite::Result<Message> {
    let file: Option<String> = row.get(6)?;
    Ok(Message {
        id: row.get(0)?,
        peer: row.get(1)?,
        outgoing: row.get(2)?,
        text: row.get(3)?,
        time: row.get(4)?,
        delivery: row.get(5)?,
        file: file
            .map(|value| {
                serde_json::from_str(&value).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        6,
                        rusqlite::types::Type::Text,
                        Box::new(error),
                    )
                })
            })
            .transpose()?,
        transfer: row.get(7)?,
        progress: row.get(8)?,
        reply: row.get(9)?,
    })
}

impl Store {
    pub fn open(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(root.join("files"))?;
        let connection = Connection::open(root.join("lanword.sqlite3"))?;
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.execute_batch("
            PRAGMA journal_mode=WAL;
            PRAGMA synchronous=FULL;
            CREATE TABLE IF NOT EXISTS config (key TEXT PRIMARY KEY, value BLOB NOT NULL);
            CREATE TABLE IF NOT EXISTS contacts (id TEXT PRIMARY KEY, profile TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS messages (
                id BLOB NOT NULL, peer TEXT NOT NULL, outgoing INTEGER NOT NULL,
                text TEXT NOT NULL, time INTEGER NOT NULL, delivery TEXT NOT NULL,
                file TEXT, transfer TEXT, progress INTEGER NOT NULL DEFAULT 0, reply BLOB,
                PRIMARY KEY(peer, outgoing, id)
            );
            CREATE INDEX IF NOT EXISTS timeline ON messages(peer, time);
            CREATE INDEX IF NOT EXISTS pending ON messages(outgoing, delivery, transfer);
            CREATE TABLE IF NOT EXISTS outbox (
                seq INTEGER PRIMARY KEY AUTOINCREMENT, peer TEXT NOT NULL, packet TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS preferences (
                peer TEXT PRIMARY KEY, pinned INTEGER NOT NULL DEFAULT 0, muted INTEGER NOT NULL DEFAULT 0
            );
        ")?;
        Ok(Self { connection, root })
    }

    pub fn config(&self, key: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .connection
            .query_row("SELECT value FROM config WHERE key=?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn put(&self, key: &str, value: &[u8]) -> Result<()> {
        self.connection.execute(
            "INSERT INTO config VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn settings(&self) -> Result<Settings> {
        self.config("settings")?
            .map(|v| serde_json::from_slice(&v).map_err(Into::into))
            .unwrap_or_else(|| Ok(Settings::default()))
    }

    pub fn contact(&self, contact: &Contact) -> Result<()> {
        self.connection.execute("INSERT INTO contacts VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET profile=excluded.profile",
            params![contact.id, serde_json::to_string(contact)?])?;
        Ok(())
    }

    pub fn contacts(&self) -> Result<Vec<Contact>> {
        let mut statement = self.connection.prepare("SELECT profile FROM contacts")?;
        let rows = statement.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
    }

    pub fn insert(&self, message: &Message) -> Result<bool> {
        let file = message
            .file
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let changed = self.connection.execute(
            "INSERT OR IGNORE INTO messages(id,peer,outgoing,text,time,delivery,file,transfer,reply)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![message.id, message.peer, message.outgoing, message.text, message.time,
                message.delivery, file, message.transfer, message.reply],
        )?;
        Ok(changed != 0)
    }

    pub fn message(&self, peer: &str, outgoing: bool, id: Uuid) -> Result<Option<Message>> {
        Ok(self
            .connection
            .query_row(
                &format!(
                    "SELECT {MESSAGE_FIELDS} FROM messages WHERE peer=?1 AND outgoing=?2 AND id=?3"
                ),
                params![peer, outgoing, id],
                message,
            )
            .optional()?)
    }

    pub fn timeline(&self, peer: &str, limit: u32) -> Result<Vec<Message>> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {MESSAGE_FIELDS} FROM messages WHERE peer=?1 ORDER BY time DESC,rowid DESC LIMIT ?2"
        ))?;
        let mut result = statement
            .query_map(params![peer, limit], message)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        result.reverse();
        Ok(result)
    }

    pub fn pending(&self, peer: &str) -> Result<Vec<Message>> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {MESSAGE_FIELDS} FROM messages WHERE peer=?1 AND outgoing=1 AND delivery='queued'
             AND (transfer IS NULL OR transfer!='cancelled') ORDER BY time,rowid LIMIT 20"
        ))?;
        Ok(statement
            .query_map([peer], message)?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn downloads(&self) -> Result<Vec<Message>> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {MESSAGE_FIELDS} FROM messages WHERE outgoing=0 AND transfer='accepted' ORDER BY time"
        ))?;
        Ok(statement
            .query_map([], message)?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn queue(connection: &Connection, peer: &str, packet: &Packet) -> Result<()> {
        connection.execute(
            "INSERT INTO outbox(peer,packet) VALUES(?1,?2)",
            params![peer, serde_json::to_string(packet)?],
        )?;
        Ok(())
    }

    pub fn controls(&self, peer: &str) -> Result<Vec<(i64, Packet)>> {
        let mut statement = self
            .connection
            .prepare("SELECT seq,packet FROM outbox WHERE peer=?1 ORDER BY seq LIMIT 30")?;
        let rows = statement.query_map([peer], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?;
        rows.map(|row| {
            let (seq, packet) = row?;
            Ok((seq, serde_json::from_str(&packet)?))
        })
        .collect()
    }

    pub fn mark_read(&mut self, peer: &str, ids: &[Uuid]) -> Result<()> {
        let transaction = self.connection.transaction()?;
        for id in ids {
            if transaction.execute(
                "UPDATE messages SET delivery='read' WHERE peer=?1 AND id=?2 AND outgoing=0 AND delivery='delivered'",
                params![peer, id],
            )? != 0 {
                Self::queue(&transaction, peer, &Packet::Read(*id))?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn decide(&mut self, peer: &str, outgoing: bool, id: Uuid, status: &str) -> Result<()> {
        let condition = match (outgoing, status) {
            (false, "accepted" | "rejected") => "transfer='offered'",
            (_, "cancelled") => "transfer IN ('offered','accepted')",
            (false, "complete") => "transfer='accepted'",
            _ => return Err("invalid transfer decision".into()),
        };
        let transaction = self.connection.transaction()?;
        let changed = transaction.execute(
            &format!("UPDATE messages SET transfer=?1 WHERE peer=?2 AND outgoing=?3 AND id=?4 AND {condition}"),
            params![status, peer, outgoing, id],
        )?;
        if changed != 0 {
            Self::queue(
                &transaction,
                peer,
                &Packet::Decision {
                    id,
                    outgoing: !outgoing,
                    status: status.into(),
                },
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn file(&self, peer: &str, id: Uuid, outgoing: bool) -> PathBuf {
        let prefix = if outgoing { "sent" } else { "received" };
        self.root
            .join("files")
            .join(format!("{prefix}-{peer}-{id}"))
    }

    pub fn backup(&self, destination: &Path) -> Result<()> {
        fs::create_dir(destination)?;
        let mut database = Connection::open(destination.join("lanword.sqlite3"))?;
        rusqlite::backup::Backup::new(&self.connection, &mut database)?.run_to_completion(
            128,
            Duration::from_millis(10),
            None,
        )?;
        fs::create_dir(destination.join("files"))?;
        for file in fs::read_dir(self.root.join("files"))? {
            let file = file?;
            if file.file_type()?.is_file() && file.path().extension().is_none() {
                let target = destination.join("files").join(file.file_name());
                fs::copy(file.path(), &target)?;
                fs::OpenOptions::new()
                    .write(true)
                    .open(target)?
                    .sync_all()?;
            }
        }
        Ok(())
    }
}
