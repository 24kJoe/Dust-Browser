use crate::engine::text;
use crate::events::TabId;
use browser_core::{Url, address::display_host, download_risk::is_risky};
use serde_json::{Value, json};
use std::path::PathBuf;
use webview2_com::Microsoft::Web::WebView2::Win32::*;

pub struct Download {
    pub id: usize,
    pub tab: TabId,
    pub private: bool,
    pub path: PathBuf,
    pub from: String,
    pub operation: ICoreWebView2DownloadOperation,
    state: COREWEBVIEW2_DOWNLOAD_STATE,
    reason: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON,
    received: i64,
    total: i64,
}

impl Download {
    pub fn new(id: usize, tab: TabId, private: bool, path: String, operation: ICoreWebView2DownloadOperation) -> Self {
        let from = Url::parse(&text(|v| unsafe { operation.Uri(v) })).map(|u| display_host(&u)).unwrap_or_default();
        let mut download = Self {
            id, tab, private, path: path.into(), from, operation,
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
    }

    pub fn active(&self) -> bool {
        self.state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS
    }

    pub fn done(&self) -> bool {
        self.state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED
    }

    pub fn name(&self) -> String {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }

    pub fn describe(&self) -> Value {
        let status = if self.active() {
            let progress =
                if self.total > 0 { format!("{} of {}", size(self.received), size(self.total)) } else { size(self.received) };
            // The engine holds these until its own prompt is answered.
            if is_risky(&self.name()) { format!("{progress}. Choose what to do in the download prompt.") } else { progress }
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
        json!({ "id": self.id, "name": self.name(), "status": status, "active": self.active(), "done": self.done(),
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
