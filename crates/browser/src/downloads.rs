use crate::engine::text;
use crate::events::{TabId, WindowId};
use browser_core::{Url, address::display_host, download_log::{End, Logged}, download_risk::is_risky, say, words::tr};
use serde_json::{Value, json};
use std::{path::PathBuf, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use webview2_com::Microsoft::Web::WebView2::Win32::*;

pub struct Download {
    pub id: usize,
    pub tab: TabId,
    pub window: WindowId,
    pub path: PathBuf,
    pub from: String,
    pub operation: ICoreWebView2DownloadOperation,
    pub private: bool,
    /// Its number in the list that is kept, once it is over.
    pub logged: Option<usize>,
    pub at: u64,
    /// Bytes per second, measured from this moment and amount.
    speed: f64,
    since: (Instant, i64),
    state: COREWEBVIEW2_DOWNLOAD_STATE,
    reason: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON,
    received: i64,
    total: i64,
    /// Since when all of it is here.
    whole: Option<Instant>,
}

/// SmartScreen answers in about a second when it knows a program.
pub const PATIENCE: Duration = Duration::from_secs(3);

impl Download {
    pub fn new(id: usize, tab: TabId, window: WindowId, private: bool, path: String, operation: ICoreWebView2DownloadOperation) -> Self {
        let from = Url::parse(&text(|v| unsafe { operation.Uri(v) })).map(|u| display_host(&u)).unwrap_or_default();
        let mut download = Self {
            id, tab, window, path: path.into(), from, operation, private, logged: None, at: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()),
            speed: 0.0, since: (Instant::now(), 0),
            state: COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, reason: Default::default(), received: 0, total: -1, whole: None,
        };
        download.update();
        download
    }

    pub fn update(&mut self) {
        if !self.active() {
            return;
        }
        unsafe {
            let _ = self.operation.BytesReceived(&mut self.received);
            let _ = self.operation.TotalBytesToReceive(&mut self.total);
            let _ = self.operation.InterruptReason(&mut self.reason);
            let _ = self.operation.State(&mut self.state);
        }
        self.whole = self.checked().then(|| self.whole.unwrap_or_else(Instant::now));
        let past = self.since.0.elapsed().as_secs_f64();
        if past >= 1.0 {
            let now = (self.received - self.since.1).max(0) as f64 / past;
            self.speed = if self.speed == 0.0 { now } else { self.speed * 0.6 + now * 0.4 };
            self.since = (Instant::now(), self.received);
        }
        let path = text(|v| unsafe { self.operation.ResultFilePath(v) });
        if !path.is_empty() {
            self.path = path.into();
        }
    }

    /// Not over yet. A paused one can still go on.
    pub fn active(&self) -> bool {
        self.state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS || self.paused()
    }

    /// A program that has arrived, but that the engine hasn't let go of yet.
    pub fn checked(&self) -> bool {
        self.state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS && self.total > 0 && self.received >= self.total && is_risky(&self.name())
    }

    /// SmartScreen doesn't know it, and waits for the person.
    pub fn asks(&self) -> bool {
        self.checked() && self.whole.is_some_and(|since| since.elapsed() >= PATIENCE)
    }

    pub fn paused(&self) -> bool {
        self.state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED && self.reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED
    }

    pub fn pause_or_go_on(&mut self) {
        unsafe {
            let _ = if self.paused() { self.operation.Resume() } else { self.operation.Pause() };
        }
        self.speed = 0.0;
        self.since = (Instant::now(), self.received);
    }

    /// What is kept of it once it is over.
    pub fn log(&self) -> Logged {
        let end = if self.done() { End::Done } else {
            match self.reason {
                COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => End::Canceled,
                COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS
                | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY
                | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => End::Blocked,
                COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => End::NoSpace,
                _ => End::Failed,
            }
        };
        Logged { id: self.id, path: self.path.clone(), from: self.from.clone(), size: self.received, at: self.at, end }
    }

    pub fn done(&self) -> bool {
        self.state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED
    }

    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    pub fn describe(&self) -> Value {
        let status = if self.asks() {
            tr("Microsoft SmartScreen isn't sure about this program. It waits for your answer.")
        } else if self.active() {
            let progress =
                if self.total > 0 { say!("{0} of {1}", size(self.received), size(self.total)) } else { size(self.received) };
            if self.paused() { say!("Paused at {0~}", progress) } else { progress }
        } else if self.done() {
            say!("Done, {0} from {1}", size(self.received), self.from)
        } else {
            tr(describe_end(self.log().end))
        };
        json!({ "id": self.id, "name": self.name(), "status": status, "active": self.active(), "review": false, "asks": self.asks(), "done": self.done(), "paused": self.paused(),
                "from": self.from, "at": self.at, "speed": self.speed.round(), "missing": self.done() && !self.path.exists(),
                "received": self.received, "total": self.total })
    }
}

fn describe_end(end: End) -> &'static str {
    match end {
        End::Done => "Done",
        End::Canceled => "Canceled",
        End::Blocked => "Blocked because it may be harmful",
        End::NoSpace => "Stopped: not enough space on the disk",
        End::Failed => "Didn't finish. Try downloading it again.",
    }
}

/// One from an earlier time, in the same words.
pub fn describe_logged(item: &Logged) -> Value {
    let done = item.end == End::Done;
    let status = if done { say!("Done, {0} from {1}", size(item.size), item.from) } else { tr(describe_end(item.end)) };
    json!({ "id": item.id, "name": item.name(), "status": status, "active": false, "review": false, "done": done, "paused": false,
            "from": item.from, "at": item.at, "speed": 0, "missing": done && !item.path.exists(), "received": item.size, "total": item.size })
}

fn size(bytes: i64) -> String {
    let bytes = bytes.max(0) as f64;
    match bytes {
        b if b < 1e3 => say!("{0} bytes", b),
        b if b < 1e6 => say!("{0} KB", format!("{:.0}", b / 1e3)),
        b if b < 1e9 => say!("{0} MB", format!("{:.1}", b / 1e6)),
        b => say!("{0} GB", format!("{:.2}", b / 1e9)),
    }
}
