use crate::{commands::known_conversation, model::*, network::Lanword, rooms, storage::Store};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;
type AppState<'a> = State<'a, Arc<Lanword>>;
type Reply<T> = std::result::Result<T, String>;
fn reply<T>(r: Result<T>) -> Reply<T> {
    r.map_err(|e| e.to_string())
}

#[derive(Serialize, Deserialize)]
pub struct Change {
    pub room: Option<String>,
    id: Uuid,
    outgoing: bool,
    kind: String,
    value: String,
}

pub fn receipt(state: &Lanword, peer: &str, id: Uuid, read: bool) -> Result<()> {
    let store = state.store.lock().unwrap();
    store.connection.execute("INSERT INTO extras(chat,id,outgoing,delivered,seen)
SELECT peer,id,1,?3,?4 FROM messages WHERE peer=?1 AND id=?2 AND outgoing=1 AND room IS NULL
ON CONFLICT(chat,id,outgoing) DO UPDATE SET delivered=coalesce(delivered,excluded.delivered),seen=coalesce(seen,excluded.seen)",params![peer,id,now(),read.then(now)])?;
    Ok(())
}

pub fn timeline(state: &Lanword, chat: &str, limit: u32) -> Result<Vec<Value>> {
    let store = state.store.lock().unwrap();
    let mut extra=store.connection.prepare("SELECT reply,edited,pinned,delivered,seen FROM extras WHERE chat=?1 AND id=?2 AND outgoing=?3")?;
    let mut reactions=store.connection.prepare("SELECT emoji,count(*),max(actor=?4) FROM reactions WHERE chat=?1 AND id=?2 AND outgoing=?3 GROUP BY emoji")?;
    let mut result = Vec::new();
    for m in store.timeline(chat, limit)? {
        let mut item = serde_json::to_value(&m)?;
        if let Some((reply, edited, pinned, delivered, seen)) = extra
            .query_row(params![chat, m.id, m.outgoing], |r| {
                Ok((
                    r.get::<_, Option<Uuid>>(0)?,
                    r.get::<_, Option<i64>>(1)?,
                    r.get::<_, bool>(2)?,
                    r.get::<_, Option<i64>>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                ))
            })
            .optional()?
        {
            if reply.is_some() {
                item["reply"] = json!(reply);
            }
            item["edited"] = json!(edited);
            item["pinned"] = json!(pinned);
            item["deliveredAt"] = json!(delivered);
            item["seenAt"] = json!(seen);
        }
        let list=reactions.query_map(params![chat,m.id,m.outgoing,state.id],|r|Ok(json!({"emoji":r.get::<_,String>(0)?,"count":r.get::<_,u32>(1)?,"mine":r.get::<_,bool>(2)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
        item["reactions"] = json!(list);
        result.push(item);
    }
    Ok(result)
}

fn apply(
    db: &Connection,
    chat: &str,
    actor: &str,
    out: bool,
    c: &Change,
    local: bool,
) -> Result<bool> {
    let shared = rooms::is_shared(chat);
    let id = c.id;
    let sql = if shared {
        "SELECT EXISTS(SELECT 1 FROM shared_messages WHERE room=?1 AND id=?2 AND outgoing=?3)"
    } else {
        "SELECT EXISTS(SELECT 1 FROM messages WHERE peer=?1 AND room IS NULL AND id=?2 AND outgoing=?3)"
    };
    if !db.query_row(sql, params![chat, id, out], |r| r.get::<_, bool>(0))? {
        return Ok(false);
    }
    if matches!(c.kind.as_str(), "edit" | "remove") {
        if out != local {
            return Ok(false);
        }
        if shared && !local && !db.query_row("SELECT EXISTS(SELECT 1 FROM extras WHERE chat=?1 AND id=?2 AND sender=?3 AND outgoing=0)",params![chat,id,actor],|r|r.get::<_,bool>(0))?{return Ok(false);}
    }
    db.execute(
        "INSERT OR IGNORE INTO extras(chat,id,outgoing) VALUES(?1,?2,?3)",
        params![chat, id, out],
    )?;
    match c.kind.as_str() {
        "pin" if local => {
            db.execute(
                "UPDATE extras SET pinned=1-pinned WHERE chat=?1 AND id=?2 AND outgoing=?3",
                params![chat, id, out],
            )?;
        }
        "hide" if local => {
            // Keep an unsent private payload until its delivery is acknowledged.
            if shared {
                db.execute(
                    "UPDATE shared_messages SET text='',read=1 WHERE room=?1 AND id=?2",
                    params![chat, id],
                )?;
            } else {
                db.execute("UPDATE messages SET text='' WHERE room IS NULL AND peer=?1 AND outgoing=?2 AND id=?3 AND delivery!='queued'",params![chat,out,id])?;
            }
            db.execute(
                "UPDATE extras SET hidden=1,pinned=0 WHERE chat=?1 AND id=?2 AND outgoing=?3",
                params![chat, id, out],
            )?;
        }
        "remove" => {
            if shared {
                db.execute(
                    "UPDATE shared_messages SET text='',read=1 WHERE room=?1 AND id=?2",
                    params![chat, id],
                )?;
            } else {
                db.execute("UPDATE messages SET text='',delivery='read' WHERE peer=?1 AND id=?2 AND outgoing=?3 AND room IS NULL",params![chat,id,out])?;
            }
            if local {
                db.execute("DELETE FROM outbox WHERE json_extract(packet,'$.Shared.id')=?1 OR json_extract(packet,'$.Change.id')=?1",[id.to_string()])?;
            }
            db.execute(
                "UPDATE extras SET hidden=1,pinned=0 WHERE chat=?1 AND id=?2 AND outgoing=?3",
                params![chat, id, out],
            )?;
            db.execute("UPDATE messages SET transfer='cancelled' WHERE coalesce(room,peer)=?1 AND id=?2 AND outgoing=?3 AND transfer IN ('accepted','offered')",params![chat,id,out])?;
        }
        "edit" => {
            let text = text_message(&c.value, true)?;
            if local && shared {
                db.execute("UPDATE outbox SET packet=json_set(packet,'$.Shared.text',?2) WHERE json_extract(packet,'$.Shared.id')=?1",params![id.to_string(),text])?;
            }
            let sql = if shared {
                "UPDATE shared_messages SET text=?4 WHERE room=?1 AND id=?2 AND outgoing=?3 AND NOT EXISTS(SELECT 1 FROM messages WHERE room=?1 AND id=?2)"
            } else {
                "UPDATE messages SET text=?4 WHERE peer=?1 AND id=?2 AND outgoing=?3 AND room IS NULL AND file IS NULL"
            };
            if db.execute(sql, params![chat, id, out, text])? == 0 {
                return Ok(false);
            }
            db.execute(
                "UPDATE extras SET edited=?4 WHERE chat=?1 AND id=?2 AND outgoing=?3",
                params![chat, id, out, now()],
            )?;
        }
        "react" => {
            if !["", "👍", "❤️", "😂", "👏", "😮", "😢", "🙏", "🔥"].contains(&c.value.as_str())
            {
                return Ok(false);
            }
            db.execute(
                "DELETE FROM reactions WHERE chat=?1 AND id=?2 AND outgoing=?3 AND actor=?4",
                params![chat, id, out, actor],
            )?;
            if !c.value.is_empty() {
                db.execute(
                    "INSERT INTO reactions VALUES(?1,?2,?3,?4,?5)",
                    params![chat, id, out, actor, c.value],
                )?;
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

pub fn incoming(state: &Lanword, peer: &str, c: &Change) -> Result<bool> {
    if c.kind == "seen" {
        return Ok(state.store.lock().unwrap().connection.execute(
            "UPDATE audience SET seen=coalesce(seen,?3),delivered=coalesce(delivered,?3) WHERE id=?1 AND peer=?2 AND EXISTS(SELECT 1 FROM shared_messages WHERE room=?4 AND id=?1 AND outgoing=1)",
            params![c.id,peer,now(),c.room])?>0);
    }
    if !matches!(c.kind.as_str(), "react" | "edit" | "remove") {
        return Ok(false);
    }
    let chat = c.room.as_deref().unwrap_or(peer);
    let mut store = state.store.lock().unwrap();
    let tx = store.connection.transaction()?;
    let out = if c.room.is_some() {
        if chat != rooms::PUBLIC
            && !rooms::active(&tx, chat, &state.id)
                .is_ok_and(|r| r.members.iter().any(|m| m == peer))
        {
            return Ok(false);
        }
        tx.query_row(
            "SELECT outgoing FROM shared_messages WHERE room=?1 AND id=?2",
            params![chat, c.id],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(false)
    } else {
        !c.outgoing
    };
    let changed = apply(&tx, chat, peer, out, c, false)?;
    tx.commit()?;
    Ok(changed)
}

#[tauri::command]
pub fn message_action(
    app: AppHandle,
    state: AppState<'_>,
    peer: String,
    id: Uuid,
    outgoing: bool,
    kind: String,
    value: String,
) -> Reply<()> {
    reply((|| {
        let shared = rooms::is_shared(&peer);
        let sync = matches!(kind.as_str(), "react" | "remove" | "edit");
        let c = Change {
            room: shared.then(|| peer.clone()),
            id,
            outgoing,
            kind,
            value,
        };
        let mut store = state.store.lock().unwrap();
        let tx = store.connection.transaction()?;
        if !apply(&tx, &peer, &state.id, outgoing, &c, true)? {
            return Err("Message unavailable".into());
        }
        if shared
            && outgoing
            && matches!(c.kind.as_str(), "remove" | "edit")
            && !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM audience WHERE id=?1)",
                [id],
                |r| r.get::<_, bool>(0),
            )?
        {
            return Err("Missing recipient history".into());
        }
        let mut targets = vec![];
        if sync {
            targets = if peer == rooms::PUBLIC {
                if outgoing {
                    tx.prepare("SELECT peer FROM audience WHERE id=?1")?
                        .query_map([id], |r| r.get(0))?
                        .collect::<rusqlite::Result<Vec<String>>>()?
                } else {
                    state.reachable_peers().into_keys().collect()
                }
            } else if shared {
                rooms::active(&tx, &peer, &state.id)?.members
            } else {
                vec![peer.clone()]
            };
            if outgoing && shared {
                targets.retain(|p| {
                    tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM audience WHERE id=?1 AND peer=?2)",
                        params![id, p],
                        |r| r.get(0),
                    )
                    .unwrap_or(false)
                });
            }
            let packet = Packet::Change(c);
            for target in targets.iter().filter(|x| **x != state.id) {
                Store::queue(&tx, target, &packet)?;
            }
        }
        tx.commit()?;
        drop(store);
        for target in targets {
            state.wake(&target);
        }
        let _ = app.emit("lanword-change", peer);
        Ok(())
    })())
}

#[tauri::command]
pub fn draft(state: AppState<'_>, peer: String, text: Option<String>) -> Reply<String> {
    reply((|| {
        let key = format!("draft:{peer}");
        let store = state.store.lock().unwrap();
        if let Some(text) = text {
            if text.len() > 64000 {
                return Err("Draft too long".into());
            }
            store.put(&key, text.as_bytes())?;
            return Ok(String::new());
        }
        Ok(String::from_utf8(store.config(&key)?.unwrap_or_default())?)
    })())
}

#[tauri::command]
pub fn chat_items(
    state: AppState<'_>,
    peer: String,
    query: String,
    mode: String,
) -> Reply<Vec<Value>> {
    reply((|| {
        let store = state.store.lock().unwrap();
        if mode == "schedule" {
            let mut stmt = store
                .connection
                .prepare("SELECT id,text,due FROM scheduled WHERE peer=?1 ORDER BY due")?;
            return Ok(stmt.query_map([peer],|r|Ok(json!({"id":r.get::<_,Uuid>(0)?,"text":r.get::<_,String>(1)?,"time":r.get::<_,i64>(2)?})))?.collect::<rusqlite::Result<_>>()?);
        }
        let source = if rooms::is_shared(&peer) {
            "SELECT id,text,time,outgoing,seq FROM shared_visible WHERE room=?1"
        } else {
            "SELECT id,coalesce(json_extract(file,'$.name'),text) text,time,outgoing,seq FROM direct_visible WHERE peer=?1"
        };
        let mut stmt=store.connection.prepare(&format!("WITH history AS (SELECT *,row_number() OVER(ORDER BY time DESC,seq DESC) AS depth FROM ({source}))
SELECT id,text,time,depth FROM history h WHERE instr(lower(text),lower(?2))>0 AND (?3=0 OR EXISTS(SELECT 1 FROM extras WHERE chat=?1 AND id=h.id AND outgoing=h.outgoing AND pinned=1)) ORDER BY depth LIMIT 100"))?;
        Ok(stmt.query_map(params![peer,query,mode=="pins"],|r|Ok(json!({"id":r.get::<_,Uuid>(0)?,"text":r.get::<_,String>(1)?,"time":r.get::<_,i64>(2)?,"depth":r.get::<_,usize>(3)?})))?.collect::<rusqlite::Result<_>>()?)
    })())
}

static TIMER: tokio::sync::Notify = tokio::sync::Notify::const_new();
#[tauri::command]
pub fn schedule(
    state: AppState<'_>,
    peer: String,
    text: String,
    due: i64,
    cancel: Option<Uuid>,
) -> Reply<()> {
    reply((|| {
        if let Some(id) = cancel {
            state.store.lock().unwrap().connection.execute(
                "DELETE FROM scheduled WHERE peer=?1 AND id=?2",
                params![peer, id],
            )?;
        } else {
            known_conversation(&state, &peer)?;
            if due <= now() {
                return Err("Choose a future time".into());
            }
            state.store.lock().unwrap().connection.execute(
                "INSERT INTO scheduled VALUES(?1,?2,?3,?4)",
                params![Uuid::new_v4(), peer, text_message(&text, true)?, due],
            )?;
        }
        TIMER.notify_one();
        Ok(())
    })())
}

fn dispatch(state: &Lanword, id: Uuid, peer: &str, text: &str) -> Result<()> {
    if rooms::is_shared(peer) {
        return rooms::send(state, peer.into(), text, None, None, Some(id));
    }
    let mut store = state.store.lock().unwrap();
    let tx = store.connection.transaction()?;
    if tx.execute("DELETE FROM scheduled WHERE id=?1", [id])? == 0 {
        return Ok(());
    }
    tx.execute(
        "INSERT INTO messages(id,peer,outgoing,text,time,delivery) VALUES(?1,?2,1,?3,?4,'queued')",
        params![id, peer, text, now()],
    )?;
    tx.commit()?;
    drop(store);
    state.wake(peer);
    Ok(())
}

fn run_due(app: &AppHandle, state: &Lanword) -> Result<i64> {
    let jobs = {
        let store = state.store.lock().unwrap();
        let mut q = store
            .connection
            .prepare("SELECT id,peer,text FROM scheduled WHERE due<=?1 ORDER BY due")?;
        q.query_map([now()], |r| {
            Ok((
                r.get::<_, Uuid>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (id, peer, text) in jobs {
        if dispatch(state, id, &peer, &text).is_ok() {
            let _ = app.emit("lanword-change", peer);
        }
    }
    Ok(state
        .store
        .lock()
        .unwrap()
        .connection
        .query_row("SELECT min(due) FROM scheduled", [], |row| {
            row.get::<_, Option<i64>>(0)
        })?
        .unwrap_or(0))
}
pub fn start(app: AppHandle, state: Arc<Lanword>) {
    tauri::async_runtime::spawn(async move {
        loop {
            let (s, a) = (state.clone(), app.clone());
            let due = tokio::task::spawn_blocking(move || run_due(&a, &s))
                .await
                .ok()
                .and_then(|v| v.ok())
                .unwrap_or(1);
            if due == 0 {
                TIMER.notified().await;
            } else {
                let wait = if due <= now() {
                    5000
                } else {
                    (due - now()).clamp(1, 30000)
                };
                let _ = tokio::time::timeout(
                    std::time::Duration::from_millis(wait as u64),
                    TIMER.notified(),
                )
                .await;
            }
        }
    });
}

#[tauri::command]
pub fn mark_unread(app: AppHandle, state: AppState<'_>, peer: String) -> Reply<()> {
    reply(
        state
            .store
            .lock()
            .unwrap()
            .put(&format!("unread:{peer}"), b"1"),
    )?;
    let _ = app.emit("lanword-change", peer);
    Ok(())
}

pub fn shared_read(tx: &Connection, room: &str, id: Uuid) -> Result<()> {
    if let Some(sender)=tx.query_row("SELECT sender FROM extras WHERE chat=?1 AND id=?2 AND outgoing=0 AND sender IS NOT NULL",params![room,id],|row|row.get::<_,String>(0)).optional()?{
        Store::queue(tx,&sender,&Packet::Change(Change{room:Some(room.into()),id,outgoing:false,kind:"seen".into(),value:String::new()}))?;
    }
    Ok(())
}

#[tauri::command]
pub fn audience(state: AppState<'_>, id: Uuid) -> Reply<Vec<Value>> {
    reply((|| {
        let store = state.store.lock().unwrap();
        let mut q=store.connection.prepare("SELECT coalesce(json_extract(c.profile,'$.name'),substr(a.peer,1,8)),a.delivered,a.seen FROM audience a LEFT JOIN contacts c ON a.peer=c.id WHERE a.id=?1 ORDER BY 1")?;
        Ok(q.query_map([id],|r|Ok(json!({"name":r.get::<_,String>(0)?,"deliveredAt":r.get::<_,Option<i64>>(1)?,"seenAt":r.get::<_,Option<i64>>(2)?})))?.collect::<rusqlite::Result<_>>()?)
    })())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_edits_require_original_sender_and_cannot_target_private_text() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE shared_messages(room TEXT,id BLOB,outgoing INTEGER,text TEXT,read INTEGER);
CREATE TABLE messages(room TEXT,id BLOB);
CREATE TABLE extras(chat TEXT,id BLOB,outgoing INTEGER,sender TEXT,edited INTEGER,PRIMARY KEY(chat,id,outgoing));").unwrap();
        let id = Uuid::new_v4();
        db.execute(
            "INSERT INTO shared_messages VALUES('public',?1,0,'hello',0)",
            [id],
        )
        .unwrap();
        db.execute(
            "INSERT INTO extras VALUES('public',?1,0,'owner',NULL)",
            [id],
        )
        .unwrap();
        let mut c = Change {
            room: Some("public".into()),
            id,
            outgoing: true,
            kind: "edit".into(),
            value: "updated".into(),
        };
        assert!(!apply(&db, "public", "other", false, &c, false).unwrap());
        assert!(!apply(&db, "public", "me", false, &c, true).unwrap());
        assert!(apply(&db, "public", "owner", false, &c, false).unwrap());
        c.kind = "remove".into();
        assert!(!apply(&db, "public", "other", false, &c, false).unwrap());
        assert_eq!(
            db.query_row("SELECT text FROM shared_messages", [], |r| r
                .get::<_, String>(0))
                .unwrap(),
            "updated"
        );
    }

    #[test]
    fn scheduled_message_dispatched_once_and_revoke_removes_pending_text() {
        let root = std::env::temp_dir().join(Uuid::new_v4().to_string());
        let state = Lanword::new(Store::open(root.clone()).unwrap(), None).unwrap();
        let id = Uuid::new_v4();
        state
            .store
            .lock()
            .unwrap()
            .connection
            .execute("INSERT INTO scheduled VALUES(?1,'peer','later',0)", [id])
            .unwrap();
        for _ in 0..2 {
            dispatch(&state, id, "peer", "later").unwrap();
        }
        {
            let store = state.store.lock().unwrap();
            assert_eq!(store.pending("peer").unwrap().len(), 1);
            let c = Change {
                room: None,
                id,
                outgoing: true,
                kind: "remove".into(),
                value: String::new(),
            };
            assert!(apply(&store.connection, "peer", &state.id, true, &c, true).unwrap());
            assert!(store.pending("peer").unwrap().is_empty());
            assert!(store.timeline("peer", 60).unwrap().is_empty());
        }
        drop(state);
        std::fs::remove_dir_all(root).unwrap();
    }
}
