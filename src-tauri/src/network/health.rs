use super::*;

pub(super) static RESUMED: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
pub fn watch_power(window: &tauri::WebviewWindow) {
    use windows_sys::Win32::{
        Foundation::HWND,
        UI::{
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::{PBT_APMRESUMEAUTOMATIC, WM_POWERBROADCAST},
        },
    };
    unsafe extern "system" fn power(
        hwnd: HWND,
        msg: u32,
        w: usize,
        l: isize,
        _: usize,
        _: usize,
    ) -> isize {
        if msg == WM_POWERBROADCAST && w == PBT_APMRESUMEAUTOMATIC as usize {
            RESUMED.store(true, Ordering::Relaxed);
        }
        // Forward all window messages, including power events, to WebView2/Tauri.
        unsafe { DefSubclassProc(hwnd, msg, w, l) }
    }
    if let Ok(hwnd) = window.hwnd() {
        // Installed on the main window thread; no borrowed callback data.
        if unsafe { SetWindowSubclass(hwnd.0, Some(power), 1, 0) } == 0 {
            eprintln!("Power notifications unavailable; using clock gap detection");
        }
    }
}

impl Lanword {
    pub(super) fn recover(&self) {
        // Retire old workers before accepting fresh beacons. The SQLite queues survive.
        for (_, peer) in self.peers.lock().unwrap().drain() {
            peer.wake.notify_one();
        }
        self.typing.lock().unwrap().clear();
        *self.last_recovery.lock().unwrap() = Some(now());
        self.profile_changed();
        self.downloads.notify_one();
    }
}

#[derive(Serialize)]
pub struct Health {
    addresses: Vec<String>,
    peers: usize,
    retrying: usize,
    queued: u64,
    transfers: u64,
    recovered: Option<i64>,
    error: Option<String>,
}

#[tauri::command]
pub fn network_health(
    state: tauri::State<'_, Arc<Lanword>>,
) -> std::result::Result<Health, String> {
    let peers = state.reachable_peers();
    let addresses = if state.local_test.is_some() {
        vec!["127.0.0.1".into()]
    } else {
        interfaces().into_iter().map(|a| a.ip.to_string()).collect()
    };
    let (queued,transfers)=state.store.lock().unwrap().connection.query_row(
        "SELECT (SELECT count(*) FROM messages WHERE outgoing=1 AND delivery='queued' AND coalesce(transfer,'')!='cancelled') +
        (SELECT count(*) FROM outbox WHERE json_type(packet,'$.Shared') IS NOT NULL),
        (SELECT count(*) FROM messages WHERE transfer='accepted')",[],|row|Ok((row.get(0)?,row.get(1)?))).map_err(|e|e.to_string())?;
    Ok(Health {
        addresses,
        peers: peers.len(),
        retrying: peers
            .values()
            .filter(|p| p.retrying.load(Ordering::Relaxed))
            .count(),
        queued,
        transfers,
        recovered: *state.last_recovery.lock().unwrap(),
        error: state.network_error.lock().unwrap().clone(),
    })
}
