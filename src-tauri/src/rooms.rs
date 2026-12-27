use crate::{model::*, network::Lanword, storage::Store};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub const PUBLIC: &str = "public";
const MAX_MEMBERS: usize = 256;

#[derive(Clone, Serialize, Deserialize)]
pub struct Room {
    pub id: String,
    pub name: String,
    pub members: Vec<String>,
    #[serde(default)]
    pub revision: u32,
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub joined: BTreeMap<String, u32>,
}

impl Room {
    pub fn owner(&self) -> &str {
        self.id.get(5..69).unwrap_or_default()
    }

    fn joined_at(&self, member: &str) -> u32 {
        self.joined.get(member).copied().unwrap_or_default()
    }

    pub fn visible(&self, local: &str, departure: Option<u32>) -> bool {
        !self.closed
            && self.members.iter().any(|id| id == local)
            && departure.is_none_or(|left| left < self.joined_at(local))
    }
}

pub fn is_shared(id: &str) -> bool {
    id == PUBLIC || id.starts_with("room-")
}

pub fn get(db: &Connection, id: &str) -> Result<Option<Room>> {
    let detail: Option<String> = db
        .query_row("SELECT detail FROM rooms WHERE id=?1", [id], |r| r.get(0))
        .optional()?;
    Ok(detail
        .map(|value| serde_json::from_str(&value))
        .transpose()?)
}

fn save(db: &Connection, room: &Room) -> Result<()> {
    db.execute(
        "INSERT INTO rooms VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET detail=excluded.detail",
        params![room.id, serde_json::to_string(room)?, now()],
    )?;
    Ok(())
}

pub fn departure(db: &Connection, room: &str) -> Result<Option<u32>> {
    Ok(db
        .query_row(
            "SELECT joined FROM room_departures WHERE room=?1",
            [room],
            |r| r.get(0),
        )
        .optional()?)
}

pub fn active(db: &Connection, room: &str, local: &str) -> Result<Room> {
    let room = get(db, room)?.ok_or("room is unavailable")?;
    if !room.visible(local, departure(db, &room.id)?) {
        return Err("room is unavailable".into());
    }
    Ok(room)
}

fn valid_name(name: &str) -> bool {
    name.len() <= 240 && name.chars().count() <= 60 && !name.chars().any(char::is_control)
}

pub fn accept_update(state: &Lanword, owner: &str, room: &Room) -> Result<bool> {
    let prefix = format!("room-{owner}-");
    if !room
        .id
        .strip_prefix(&prefix)
        .is_some_and(|id| Uuid::parse_str(id).is_ok_and(|uuid| uuid.to_string() == id))
        || !valid_name(&room.name)
        || room.members.len() > MAX_MEMBERS
        || !room.members.windows(2).all(|pair| pair[0] < pair[1])
        || !room.members.iter().all(|id| valid_peer(id))
        || (!room.closed && !room.members.iter().any(|id| id == owner))
        || (room.closed && !room.members.is_empty())
        || room
            .joined
            .iter()
            .any(|(id, rev)| !room.members.contains(id) || *rev > room.revision)
    {
        return Err("invalid room update".into());
    }
    let mut store = state.store.lock().unwrap();
    let transaction = store.connection.transaction()?;
    if get(&transaction, &room.id)?.is_some_and(|old| old.closed || old.revision >= room.revision) {
        return Ok(false);
    }
    save(&transaction, room)?;
    prune_messages(&transaction, room, &state.id)?;
    transaction.commit()?;
    Ok(true)
}

pub fn create(state: &Lanword, name: String, mut recipients: Vec<String>) -> Result<String> {
    let name = name.trim().to_owned();
    recipients.sort_unstable();
    recipients.dedup();
    if !valid_name(&name) || recipients.is_empty() || recipients.len() >= MAX_MEMBERS {
        return Err("invalid room name or member count".into());
    }
    let available = state.reachable_peers();
    if recipients
        .iter()
        .any(|id| !available.get(id).is_some_and(|p| p.managed_rooms))
    {
        return Err("one or more members are unavailable".into());
    }
    let mut store = state.store.lock().unwrap();
    if store.settings()?.name.is_empty() {
        return Err("profile unavailable".into());
    }
    let mut members = recipients.clone();
    members.push(state.id.clone());
    members.sort_unstable();
    let room = Room {
        id: format!("room-{}-{}", state.id, Uuid::new_v4()),
        name,
        members,
        revision: 0,
        closed: false,
        joined: BTreeMap::new(),
    };
    let transaction = store.connection.transaction()?;
    save(&transaction, &room)?;
    let id = room.id.clone();
    let packet = Packet::RoomInvite(room);
    for recipient in recipients {
        Store::queue(&transaction, &recipient, &packet)?;
    }
    transaction.commit()?;
    Ok(id)
}

pub fn edit(
    state: &Lanword,
    id: &str,
    revision: u32,
    name: String,
    mut members: Vec<String>,
) -> Result<()> {
    let name = name.trim().to_owned();
    members.push(state.id.clone());
    members.sort_unstable();
    members.dedup();
    if !valid_name(&name) || members.len() > MAX_MEMBERS {
        return Err("invalid room name or member count".into());
    }
    let available = state.reachable_peers();
    let mut store = state.store.lock().unwrap();
    let transaction = store.connection.transaction()?;
    let current = active(&transaction, id, &state.id)?;
    if current.owner() != state.id {
        return Err("only the room owner can edit".into());
    }
    if current.revision != revision {
        return Err("room members changed".into());
    }
    let mut updated = current.clone();
    updated.name = name;
    updated.revision += 1;
    updated.joined.retain(|member, _| members.contains(member));
    for member in members.iter().filter(|id| !current.members.contains(id)) {
        if !available.get(member).is_some_and(|p| p.managed_rooms) {
            return Err("one or more members are unavailable".into());
        }
        updated.joined.insert(member.clone(), updated.revision);
    }
    updated.members = members;
    if updated.name == current.name && updated.members == current.members {
        return Ok(());
    }
    publish(&transaction, &current, &updated, &state.id)?;
    transaction.commit()?;
    Ok(())
}

pub fn remove_or_leave(state: &Lanword, id: &str, delete: bool) -> Result<()> {
    let mut store = state.store.lock().unwrap();
    let transaction = store.connection.transaction()?;
    let room = active(&transaction, id, &state.id)?;
    let owner = room.owner();
    if delete != (owner == state.id) {
        return Err("invalid room action for this member".into());
    }
    if delete {
        let mut closed = room.clone();
        closed.revision += 1;
        closed.closed = true;
        closed.members.clear();
        closed.joined.clear();
        publish(&transaction, &room, &closed, &state.id)?;
    } else {
        let joined = room.joined_at(&state.id);
        transaction.execute(
            "INSERT INTO room_departures VALUES(?1,?2) ON CONFLICT(room) DO UPDATE SET joined=excluded.joined",
            params![id, joined],
        )?;
        prune_messages(&transaction, &room, &state.id)?;
        Store::queue(
            &transaction,
            owner,
            &Packet::RoomLeave {
                room: id.to_owned(),
                joined,
            },
        )?;
    }
    transaction.commit()?;
    Ok(())
}

pub fn accept_leave(state: &Lanword, id: &str, member: &str, joined: u32) -> Result<bool> {
    let mut store = state.store.lock().unwrap();
    let transaction = store.connection.transaction()?;
    let Some(room) = get(&transaction, id)? else {
        return Ok(false);
    };
    if room.owner() != state.id
        || room.closed
        || member == state.id
        || !room.members.iter().any(|id| id == member)
        || room.joined_at(member) != joined
    {
        return Ok(false);
    }
    let mut updated = room.clone();
    updated.revision += 1;
    updated.members.retain(|id| id != member);
    updated.joined.remove(member);
    publish(&transaction, &room, &updated, &state.id)?;
    transaction.commit()?;
    Ok(true)
}

fn publish(db: &Connection, before: &Room, after: &Room, local: &str) -> Result<()> {
    save(db, after)?;
    prune_messages(db, after, local)?;
    let recipients: BTreeSet<_> = before.members.iter().chain(&after.members).collect();
    let packet = Packet::RoomUpdate(after.clone());
    for recipient in recipients.into_iter().filter(|id| id.as_str() != local) {
        Store::queue(db, recipient, &packet)?;
    }
    Ok(())
}

fn prune_messages(db: &Connection, room: &Room, local: &str) -> Result<()> {
    db.execute(
        "UPDATE messages SET transfer='cancelled' WHERE room=?1 AND transfer IN ('offered','accepted')
         AND (?2=0 OR peer NOT IN (SELECT value FROM json_each(?3)))",
        params![room.id,room.visible(local,departure(db,&room.id)?),serde_json::to_string(&room.members)?],
    )?;
    db.execute(
        "DELETE FROM outbox WHERE coalesce(json_extract(packet,'$.Shared.room'),json_extract(packet,'$.Change.room'))=?1
         AND (?2=0 OR peer NOT IN (SELECT value FROM json_each(?3)))",
        params![
            room.id,
            room.visible(local, departure(db, &room.id)?),
            serde_json::to_string(&room.members)?
        ],
    )?;
    Ok(())
}

pub fn send(
    state: &Lanword,
    room: String,
    text: &str,
    offer: Option<(Uuid, Attachment)>,
    reply: Option<Uuid>,
    scheduled: Option<Uuid>,
) -> Result<()> {
    let public_peers = if room == PUBLIC {
        Some(state.reachable_peers())
    } else {
        None
    };
    let mut store = state.store.lock().unwrap();
    let settings = store.settings()?;
    let text = text_message(text, settings.preserve_spaces)?;
    let author = settings.name;
    if author.is_empty() || !valid_name(&author) {
        return Err("profile unavailable".into());
    }
    let (recipients, revision) = match public_peers {
        Some(peers) => (
            peers
                .into_iter()
                .filter_map(|(id, p)| p.shared_chats.then_some(id))
                .collect::<Vec<_>>(),
            0,
        ),
        None => {
            let room = active(&store.connection, &room, &state.id)?;
            (room.members, room.revision)
        }
    };
    if room == PUBLIC && recipients.is_empty() {
        return Err("no public recipients".into());
    }
    let (id, file) = match offer {
        Some((id, file)) => (id, Some(file)),
        None => (scheduled.unwrap_or_else(Uuid::new_v4), None),
    };
    let transaction = store.connection.transaction()?;
    if scheduled.is_some() && transaction.execute("DELETE FROM scheduled WHERE id=?1", [id])? == 0 {
        return Ok(());
    }
    append(&transaction, &room, id, true, &author, text)?;
    transaction.execute(
        "INSERT INTO extras(chat,id,outgoing,sender,reply) VALUES(?1,?2,1,?3,?4)",
        params![room, id, state.id, reply],
    )?;
    if let Some(file) = &file {
        // One local copy, independent authorization and progress for every recipient.
        transfer(&transaction, &room, &room, id, true, file)?;
        for peer in recipients.iter().filter(|id| **id != state.id) {
            transfer(&transaction, &room, peer, id, true, file)?;
        }
    }
    let packet = Packet::Shared {
        reply,
        file,
        room,
        id,
        text: text.to_owned(),
        author,
        revision,
    };
    for peer in recipients.iter().filter(|id| **id != state.id) {
        transaction.execute(
            "INSERT INTO audience(id,peer) VALUES(?1,?2)",
            params![id, peer],
        )?;
        Store::queue(&transaction, peer, &packet)?;
    }
    transaction.commit()?;
    drop(store);
    for id in &recipients {
        state.wake(id);
    }
    Ok(())
}

fn transfer(
    db: &Connection,
    room: &str,
    peer: &str,
    id: Uuid,
    outgoing: bool,
    file: &Attachment,
) -> Result<()> {
    db.execute(
        "INSERT INTO messages(id,peer,outgoing,text,time,delivery,file,transfer,room)
         VALUES(?1,?2,?3,'',?4,'read',?5,?6,?7)",
        params![
            id,
            peer,
            outgoing,
            now(),
            serde_json::to_string(file)?,
            if peer == room { "complete" } else { "offered" },
            room
        ],
    )?;
    Ok(())
}

pub enum Received {
    Inserted,
    Duplicate,
    WaitingForInvite,
    RoomClosed,
}

pub fn receive(
    state: &Lanword,
    peer: &str,
    room: &str,
    id: Uuid,
    author: &str,
    text: &str,
    revision: u32,
    file: Option<&Attachment>,
    reply: Option<Uuid>,
) -> Result<Received> {
    text_message(text, true)?;
    if file.is_some_and(|f| {
        f.name.is_empty() || f.name.len() > 512 || f.mime.len() > 100 || f.size > FILE_LIMIT
    }) {
        return Err("invalid shared file".into());
    }
    if !valid_name(author) || author.trim().is_empty() {
        return Err("invalid sender name".into());
    }
    let mut store = state.store.lock().unwrap();
    if room != PUBLIC {
        if !room.starts_with("room-") {
            return Err("invalid room".into());
        }
        let Some(details) = get(&store.connection, room)? else {
            return Ok(Received::WaitingForInvite);
        };
        if details.closed {
            return Ok(Received::RoomClosed);
        }
        if revision > details.revision {
            return Ok(Received::WaitingForInvite);
        }
        if !details.visible(&state.id, departure(&store.connection, room)?) {
            return Ok(Received::RoomClosed);
        }
        if !details.members.iter().any(|member| member == peer) {
            return Ok(Received::RoomClosed);
        }
    }
    let tx = store.connection.transaction()?;
    if !append(&tx, room, id, false, author, text)? {
        return Ok(Received::Duplicate);
    }
    tx.execute(
        "INSERT INTO extras(chat,id,outgoing,sender,reply) VALUES(?1,?2,0,?3,?4)",
        params![room, id, peer, reply],
    )?;
    if let Some(file) = file {
        transfer(&tx, room, peer, id, false, file)?;
    }
    tx.commit()?;
    Ok(Received::Inserted)
}

fn append(
    db: &Connection,
    room: &str,
    id: Uuid,
    outgoing: bool,
    author: &str,
    text: &str,
) -> Result<bool> {
    Ok(db.execute(
        "INSERT OR IGNORE INTO shared_messages VALUES(?1,?2,?3,?4,?5,?6,?3)",
        params![room, id, outgoing, author, text, now()],
    )? != 0)
}

pub fn timeline(db: &Connection, room: &str, limit: u32) -> Result<Vec<Message>> {
    let mut statement = db.prepare(
        "SELECT s.id,s.outgoing,s.author,s.text,s.time,s.read,m.peer,m.file,m.transfer,m.progress
         FROM shared_visible s LEFT JOIN messages m
         ON m.room=s.room AND m.id=s.id AND m.outgoing=s.outgoing AND (s.outgoing=0 OR m.peer=s.room)
         WHERE s.room=?1 ORDER BY s.time DESC,s.seq DESC LIMIT ?2",
    )?;
    let mut result = statement
        .query_map(params![room, limit], |row| {
            Ok(Message {
                id: row.get(0)?,
                peer: row
                    .get::<_, Option<String>>(6)?
                    .unwrap_or_else(|| room.to_owned()),
                outgoing: row.get(1)?,
                author: Some(row.get(2)?),
                text: row.get(3)?,
                time: row.get(4)?,
                delivery: if row.get::<_, bool>(5)? {
                    "read"
                } else {
                    "delivered"
                }
                .into(),
                file: row
                    .get::<_, Option<String>>(7)?
                    .map(|s| {
                        serde_json::from_str(&s).map_err(|e| {
                            rusqlite::Error::FromSqlConversionFailure(
                                7,
                                rusqlite::types::Type::Text,
                                Box::new(e),
                            )
                        })
                    })
                    .transpose()?,
                transfer: row.get(8)?,
                progress: row.get::<_, Option<u64>>(9)?.unwrap_or_default(),
                reply: None,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    result.reverse();
    Ok(result)
}
