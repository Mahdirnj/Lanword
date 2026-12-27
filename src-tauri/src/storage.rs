use crate::{files, model::*, rooms};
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
    pub default_download_directory: PathBuf,
}

pub struct IncomingFile {
    pub directory: PathBuf,
    pub name: Option<String>,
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
        author: None,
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
            CREATE TABLE IF NOT EXISTS received_files (
                peer TEXT NOT NULL, id BLOB NOT NULL, directory TEXT NOT NULL, name TEXT,
                PRIMARY KEY(peer, id)
            );
            CREATE TABLE IF NOT EXISTS rooms (
                id TEXT PRIMARY KEY, detail TEXT NOT NULL, created INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS room_departures (
                room TEXT PRIMARY KEY, joined INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS shared_messages (
                room TEXT NOT NULL, id BLOB NOT NULL, outgoing INTEGER NOT NULL,
                author TEXT NOT NULL, text TEXT NOT NULL, time INTEGER NOT NULL, read INTEGER NOT NULL,
                PRIMARY KEY(room, id)
            );
            CREATE TABLE IF NOT EXISTS extras(
                chat TEXT, id BLOB, outgoing INTEGER, sender TEXT, reply BLOB, edited INTEGER,
                hidden INTEGER DEFAULT 0, pinned INTEGER DEFAULT 0, delivered INTEGER, seen INTEGER,
                PRIMARY KEY(chat,id,outgoing));
            CREATE TABLE IF NOT EXISTS reactions(chat TEXT,id BLOB,outgoing INTEGER,actor TEXT,emoji TEXT,PRIMARY KEY(chat,id,outgoing,actor));
            CREATE TABLE IF NOT EXISTS scheduled(id BLOB PRIMARY KEY,peer TEXT,text TEXT,due INTEGER);
            CREATE TABLE IF NOT EXISTS audience(id BLOB,peer TEXT,delivered INTEGER,seen INTEGER,PRIMARY KEY(id,peer));
            CREATE VIEW IF NOT EXISTS direct_visible AS SELECT rowid AS seq,* FROM messages m WHERE room IS NULL AND NOT EXISTS
                (SELECT 1 FROM extras e WHERE e.chat=m.peer AND e.id=m.id AND e.outgoing=m.outgoing AND e.hidden=1);
            CREATE VIEW IF NOT EXISTS shared_visible AS SELECT rowid AS seq,* FROM shared_messages s WHERE NOT EXISTS
                (SELECT 1 FROM extras e WHERE e.chat=s.room AND e.id=s.id AND e.outgoing=s.outgoing AND e.hidden=1);
            CREATE INDEX IF NOT EXISTS shared_timeline ON shared_messages(room, time);
        ")?;
        if connection.query_row(
            "SELECT NOT EXISTS(SELECT 1 FROM pragma_table_info('messages') WHERE name='room')",
            [],
            |row| row.get::<_, bool>(0),
        )? {
            connection.execute_batch("ALTER TABLE messages ADD COLUMN room TEXT")?;
        }
        connection.execute_batch("CREATE INDEX IF NOT EXISTS shared_transfer ON messages(room,id,outgoing) WHERE room IS NOT NULL")?;
        let default_download_directory = root.join("Downloads");
        Ok(Self {
            connection,
            root,
            default_download_directory,
        })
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

    pub fn contacts(&self, only: Option<&str>) -> Result<Vec<Contact>> {
        let mut statement = self
            .connection
            .prepare("SELECT profile FROM contacts WHERE ?1 IS NULL OR id=?1")?;
        let rows = statement.query_map([only], |r| r.get::<_, String>(0))?;
        rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
    }

    pub fn insert(&self, message: &Message) -> Result<bool> {
        Self::insert_message(&self.connection, message)
    }

    pub fn insert_message(connection: &Connection, message: &Message) -> Result<bool> {
        let file = message
            .file
            .as_ref()
            .map(serde_json::to_string)
            .transpose()?;
        let changed = connection.execute(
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
        if rooms::is_shared(peer) {
            return rooms::timeline(&self.connection, peer, limit);
        }
        let mut statement = self.connection.prepare(&format!(
            "SELECT {MESSAGE_FIELDS} FROM direct_visible WHERE peer=?1 ORDER BY time DESC,seq DESC LIMIT ?2"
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
            "SELECT {MESSAGE_FIELDS} FROM messages WHERE outgoing=0 AND transfer='accepted'
             AND NOT EXISTS (SELECT 1 FROM outbox o WHERE o.peer=messages.peer
               AND json_extract(o.packet,'$.Decision.status')='accepted'
               AND upper(replace(json_extract(o.packet,'$.Decision.id'),'-',''))=hex(messages.id))
             ORDER BY time"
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

    pub fn controls(
        &self,
        peer: &str,
        managed_rooms: bool,
        actions: bool,
    ) -> Result<Vec<(i64, Packet)>> {
        let mut statement = self
            .connection
            .prepare("SELECT seq,packet FROM outbox WHERE peer=?1
                AND (?3 OR json_type(packet,'$.Change') IS NULL)
                AND (json_type(packet,'$.Change') IS NULL OR NOT EXISTS(
                  SELECT 1 FROM messages m WHERE m.peer=?1 AND m.outgoing=1 AND m.delivery='queued'
                  AND hex(m.id)=upper(replace(json_extract(packet,'$.Change.id'),'-',''))))
                AND (?2 OR (json_type(packet,'$.RoomUpdate') IS NULL AND json_type(packet,'$.RoomLeave') IS NULL))
                ORDER BY CASE WHEN json_extract(packet,'$.Shared.room')='public' THEN 0 ELSE 1 END, seq LIMIT 30")?;
        let rows = statement.query_map(params![peer, managed_rooms, actions], |r| {
            Ok((r.get(0)?, r.get::<_, String>(1)?))
        })?;
        rows.map(|row| {
            let (seq, packet) = row?;
            Ok((seq, serde_json::from_str(&packet)?))
        })
        .collect()
    }

    pub fn mark_read(&mut self, peer: &str, ids: &[Uuid]) -> Result<()> {
        let transaction = self.connection.transaction()?;
        for id in ids {
            if rooms::is_shared(peer) {
                if transaction.execute(
                    "UPDATE shared_messages SET read=1 WHERE room=?1 AND id=?2 AND outgoing=0 AND read=0",
                    params![peer, id],
                )?!=0 { crate::actions::shared_read(&transaction,peer,*id)?; }
                continue;
            }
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
        let directory = if status == "accepted" {
            let settings = self.settings()?;
            let path = settings
                .download_directory
                .as_deref()
                .unwrap_or(&self.default_download_directory);
            Some(files::local_directory(
                path,
                settings.download_directory.is_none(),
            )?)
        } else {
            None
        };
        let transaction = self.connection.transaction()?;
        let changed = transaction.execute(
            &format!("UPDATE messages SET transfer=?1 WHERE peer=?2 AND outgoing=?3 AND id=?4 AND {condition}"),
            params![status, peer, outgoing, id],
        )?;
        if changed != 0 {
            if let Some(directory) = directory {
                let directory = directory.to_str().ok_or("invalid download directory")?;
                transaction.execute(
                    "INSERT INTO received_files(peer,id,directory) VALUES(?1,?2,?3)",
                    params![peer, id, directory],
                )?;
            }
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

    pub fn incoming_file(&self, peer: &str, id: Uuid) -> Result<Option<IncomingFile>> {
        Ok(self
            .connection
            .query_row(
                "SELECT directory,name FROM received_files WHERE peer=?1 AND id=?2",
                params![peer, id],
                |row| {
                    Ok(IncomingFile {
                        directory: PathBuf::from(row.get::<_, String>(0)?),
                        name: row.get(1)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn attachment_path(&self, peer: &str, id: Uuid, outgoing: bool) -> Result<PathBuf> {
        if !outgoing {
            if let Some(incoming) = self.incoming_file(peer, id)? {
                let name = incoming.name.ok_or("file has no saved name")?;
                let path = files::local_directory(&incoming.directory, false)?.join(name);
                if path.is_file() && files::local_path(&path.canonicalize()?) {
                    return Ok(path);
                }
                return Err("received file is unavailable".into());
            }
        }
        if outgoing {
            let room: Option<String> = self.connection.query_row(
                "SELECT room FROM messages WHERE peer=?1 AND outgoing=1 AND id=?2",
                params![peer, id],
                |row| row.get(0),
            )?;
            return Ok(self.file(room.as_deref().unwrap_or(peer), id, true));
        }
        Ok(self.file(peer, id, false))
    }

    pub fn finish_download(&mut self, message: &Message, partial: &Path) -> Result<()> {
        let id = message.id;
        let peer = &message.peer;
        if !self
            .message(peer, false, id)?
            .is_some_and(|item| item.transfer.as_deref() == Some("accepted"))
        {
            return Err("transfer cancelled".into());
        }
        let file = message.file.as_ref().ok_or("file missing")?;
        if let Some(incoming) = self.incoming_file(peer, id)? {
            let directory = files::local_directory(&incoming.directory, false)?;
            if partial.try_exists()? {
                let base_name = files::safe_file_name(&file.name);
                loop {
                    let name = files::unused_file_name(&directory, &base_name)?;
                    self.connection.execute(
                        "UPDATE received_files SET name=?1 WHERE peer=?2 AND id=?3",
                        params![name, peer, id],
                    )?;
                    let destination = directory.join(name);
                    match files::publish_file(partial, &destination) {
                        Ok(()) => break,
                        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                        Err(error) => return Err(error.into()),
                    }
                }
            }
        } else if partial.try_exists()? {
            fs::rename(partial, self.file(peer, id, false))?;
        }
        if fs::metadata(self.attachment_path(peer, id, false)?)?.len() != file.size {
            return Err("received file size mismatch".into());
        }
        self.decide(peer, false, id, "complete")
    }

    pub fn clear_history(&mut self, transfers: bool) -> Result<usize> {
        let tx = self.connection.transaction()?;
        let count = if transfers {
            tx.execute(
                "DELETE FROM shared_messages WHERE EXISTS (
                    SELECT 1 FROM messages m WHERE m.room=shared_messages.room AND m.id=shared_messages.id
                ) AND NOT EXISTS (
                    SELECT 1 FROM messages m WHERE m.room=shared_messages.room AND m.id=shared_messages.id
                    AND m.transfer IN ('offered','accepted')
                )", [],
            )?;
            let removed = tx.execute(
                "DELETE FROM messages WHERE file IS NOT NULL
                 AND transfer IN ('complete','cancelled','rejected')
                 AND (room IS NULL OR NOT EXISTS (SELECT 1 FROM shared_messages s WHERE s.room=messages.room AND s.id=messages.id))",
                [],
            )?;
            tx.execute(
                "DELETE FROM received_files WHERE NOT EXISTS (
                 SELECT 1 FROM messages m WHERE m.peer=received_files.peer
                 AND m.id=received_files.id AND m.outgoing=0)",
                [],
            )?;
            removed
        } else {
            let direct = tx.execute(
                "DELETE FROM messages WHERE file IS NULL AND
                 (delivery='read' OR (outgoing=1 AND delivery='delivered'))",
                [],
            )?;
            let shared = tx.execute(
                "DELETE FROM shared_messages WHERE read=1 AND NOT EXISTS (SELECT 1 FROM messages m WHERE m.room=shared_messages.room AND m.id=shared_messages.id) AND
                 (outgoing=0 OR hex(id) NOT IN (
                    SELECT upper(replace(json_extract(packet,'$.Shared.id'),'-','')) FROM outbox
                    WHERE json_extract(packet,'$.Shared.id') IS NOT NULL
                 ))",
                [],
            )?;
            direct + shared
        };
        tx.execute_batch("DELETE FROM extras WHERE NOT EXISTS (SELECT 1 FROM messages WHERE peer=extras.chat AND room IS NULL AND id=extras.id AND outgoing=extras.outgoing) AND NOT EXISTS (SELECT 1 FROM shared_messages WHERE room=extras.chat AND id=extras.id);
        DELETE FROM reactions WHERE NOT EXISTS (SELECT 1 FROM extras WHERE chat=reactions.chat AND id=reactions.id AND outgoing=reactions.outgoing);
        DELETE FROM audience WHERE NOT EXISTS (SELECT 1 FROM shared_messages WHERE id=audience.id AND outgoing=1);")?;
        tx.commit()?;
        Ok(count)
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
        let mut statement = self.connection.prepare(
            "SELECT r.peer,r.id FROM received_files r JOIN messages m
             ON r.peer=m.peer AND r.id=m.id WHERE m.outgoing=0 AND m.transfer='complete'",
        )?;
        let received = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Uuid>(1)?))
        })?;
        for item in received {
            let (peer, id) = item?;
            let target = destination
                .join("files")
                .join(format!("received-{peer}-{id}"));
            fs::copy(self.attachment_path(&peer, id, false)?, &target)?;
            fs::OpenOptions::new()
                .write(true)
                .open(target)?
                .sync_all()?;
        }
        // The backup contains its own copies and can be restored on a different drive.
        database.execute("DELETE FROM received_files", [])?;
        Ok(())
    }
}
