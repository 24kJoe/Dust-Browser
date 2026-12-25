use crate::engine::text;
use crate::events::{TabId, WindowId};
use browser_core::{Url, address::display_host, download_risk::is_risky};
use serde_json::{Value, json};
use std::path::PathBuf;
use webview2_com::Microsoft::Web::WebView2::Win32::*;

pub struct Download {
    pub id: usize,
    pub tab: TabId,
    pub window: WindowId,
    pub path: PathBuf,
    pub from: String,
    pub operation: ICoreWebView2DownloadOperation,
    state: COREWEBVIEW2_DOWNLOAD_STATE,
    reason: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON,
    received: i64,
    total: i64,
}

impl Download {
    pub fn new(id: usize, tab: TabId, window: WindowId, path: String, operation: ICoreWebView2DownloadOperation) -> Self {
        let from = Url::parse(&text(|v| unsafe { operation.Uri(v) })).map(|u| display_host(&u)).unwrap_or_default();
        let mut download = Self {
            id, tab, window, path: path.into(), from, operation,
            state: COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, reason: Default::default(), received: 0, total: -1,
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
        // "Save as" in the engine's prompt can change where the file goes.
        let path = text(|v| unsafe { self.operation.ResultFilePath(v) });
        if !path.is_empty() {
            self.path = path.into();
        }
    }

    pub fn active(&self) -> bool {
        self.state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS
    }

    pub fn done(&self) -> bool {
        self.state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED
    }

    /// Held by the engine until its own prompt is answered.
    pub fn needs_answer(&self) -> bool {
        self.active() && is_risky(&self.name())
    }

    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    pub fn describe(&self) -> Value {
        let status = if self.active() {
            let progress =
                if self.total > 0 { format!("{} of {}", size(self.received), size(self.total)) } else { size(self.received) };
            if self.needs_answer() { format!("{progress}. Choose what to do in the download prompt.") } else { progress }
        } else if self.done() {
            format!("Done, {} from {}", size(self.received), self.from)
        } else {
            match self.reason {
                COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => "Canceled".into(),
                COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS
                | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY
                | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => "Blocked because it may be harmful".into(),
                COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => "Stopped: not enough space on the disk".into(),
                _ => "Didn't finish. Try downloading it again.".into(),
            }
        };
        json!({ "id": self.id, "name": self.name(), "status": status, "active": self.active(), "review": self.needs_answer(), "done": self.done(),
                "received": self.received, "total": self.total })
    }
}

fn size(bytes: i64) -> String {
    let bytes = bytes.max(0) as f64;
    match bytes {
        b if b < 1e3 => format!("{b} bytes"),
        b if b < 1e6 => format!("{:.0} KB", b / 1e3),
        b if b < 1e9 => format!("{:.1} MB", b / 1e6),
        b => format!("{:.2} GB", b / 1e9),
    }
}
