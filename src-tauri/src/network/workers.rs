use super::*;
use tokio::{
    sync::Semaphore,
    task::spawn_blocking,
    time::{sleep, timeout},
};

fn backoff(failures: u32) -> Duration {
    Duration::from_millis(250 << failures.min(5))
}

// A single owner serializes packets and ACKs on each authenticated channel.
// SQLite, Noise and blocking socket IO never run on the Tokio executor.
pub(super) async fn sender(app: AppHandle, state: Arc<Lanword>, id: String, wake: Arc<Notify>) {
    let mut cached = None;
    let mut version = 0;
    let mut address = None;
    let mut failures = 0;
    loop {
        if state.stopping.load(Ordering::Relaxed) {
            return;
        }
        let Ok(slot) = state.outbound.acquire().await else {
            return;
        };
        let Some(peer) = state.peers.lock().unwrap().get(&id).cloned() else {
            return;
        };
        if !Arc::ptr_eq(&peer.wake, &wake) {
            return;
        }
        if address != Some(peer.address) {
            cached = None;
            version = 0;
            address = Some(peer.address);
        }
        let retrying = peer.retrying.clone();
        let current = state.profile_version.load(Ordering::Relaxed);
        let (s, a) = (state.clone(), app.clone());
        let result = spawn_blocking(move || -> Result<Option<Channel>> {
            exchange(&a, &s, &peer, current != version, &mut cached)?;
            Ok(cached)
        })
        .await;
        drop(slot);
        match result {
            Ok(Ok(channel)) => {
                retrying.store(false, Ordering::Relaxed);
                cached = channel;
                version = current;
                failures = 0;
            }
            _ => {
                retrying.store(true, Ordering::Relaxed);
                cached = None;
                sleep(backoff(failures)).await;
                failures += 1;
                continue;
            }
        }
        // Retire idle outbound sockets before the receiver's eight-second deadline.
        if cached.is_some() {
            if timeout(Duration::from_secs(5), wake.notified())
                .await
                .is_ok()
            {
                continue;
            }
            cached = None;
        }
        wake.notified().await;
    }
}

pub(super) async fn listen(app: AppHandle, state: Arc<Lanword>, listener: TcpListener) {
    let listener = match tokio::net::TcpListener::from_std(listener) {
        Ok(listener) => listener,
        Err(e) => {
            *state.network_error.lock().unwrap() = Some(e.to_string());
            let _ = app.emit("lanword-change", ());
            return;
        }
    };
    let slots = Arc::new(Semaphore::new(64));
    let mut failures = 0;
    while !state.stopping.load(Ordering::Relaxed) {
        let (stream, address) = match listener.accept().await {
            Ok(pair) => pair,
            Err(_) => {
                sleep(backoff(failures)).await;
                failures += 1;
                continue;
            }
        };
        failures = 0;
        let Ok(permit) = slots.clone().try_acquire_owned() else {
            continue;
        };
        let Ok(stream) = stream.into_std() else {
            continue;
        };
        let (s, a) = (state.clone(), app.clone());
        spawn_blocking(move || {
            let _permit = permit;
            if s.available()
                && s.local_test.map_or_else(
                    || on_link(address.ip(), &interfaces()),
                    |_| address.ip() == IpAddr::V4(Ipv4Addr::LOCALHOST),
                )
            {
                if let Err(error) = handle(Some(&a), &s, stream) {
                    if s.local_test.is_some() {
                        eprintln!("Lanword local receiver: {error}");
                    }
                }
            }
        });
    }
}

pub(super) async fn downloads(app: AppHandle, state: Arc<Lanword>) {
    let mut failures = 0;
    while !state.stopping.load(Ordering::Relaxed) {
        let (s, a) = (state.clone(), app.clone());
        let result = spawn_blocking(move || -> Result<bool> {
            let jobs = s.store.lock().unwrap().downloads()?;
            let mut failed = false;
            for message in jobs {
                let peer = s.peers.lock().unwrap().get(&message.peer).cloned();
                if let Some(peer) = peer {
                    let id = message.id;
                    if download(&a, &s, &peer, message).is_ok() {
                        s.wake(&peer.contact.id);
                        alerts::completed(&s, &peer.contact.id);
                        s.transfer_changed(&a, &peer.contact.id, id, false);
                    } else {
                        failed = true;
                    }
                }
            }
            Ok(failed)
        })
        .await;
        if matches!(result, Ok(Ok(false))) {
            failures = 0;
            state.downloads.notified().await;
        } else {
            let _ = timeout(backoff(failures), state.downloads.notified()).await;
            failures += 1;
        }
    }
}
