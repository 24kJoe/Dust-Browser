//! Websites. They get no bridge, no permissions and no downloads yet.

use super::{born, died, host, text};
use crate::{PageEvent, PageId};
use cef::*;

fn tell(page: PageId, event: PageEvent) {
    if let Some(host) = host() {
        host.page(page, event);
    }
}

fn is_main(frame: &Option<&mut Frame>) -> bool {
    frame.as_ref().is_some_and(|f| f.is_main() == 1)
}

/// What the engine itself says about the connection of the page that is there.
fn is_secure(browser: &Browser) -> bool {
    let status = browser.host().and_then(|h| h.visible_navigation_entry()).and_then(|e| e.sslstatus());
    status.is_some_and(|s| s.is_secure_connection() == 1 && s.content_status() == SslContentStatus::NORMAL_CONTENT)
}

wrap_client! {
    pub struct PageClient {
        page: PageId,
    }

    impl Client {
        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(Display::new(self.page))
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(Life::new(self.page))
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(Loads::new(self.page))
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(Requests::new(self.page))
        }

        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(Permissions::new())
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(Downloads::new())
        }
    }
}

wrap_display_handler! {
    struct Display {
        page: PageId,
    }

    impl DisplayHandler {
        fn on_address_change(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, url: Option<&CefString>) {
            if let (true, Some(url)) = (is_main(&frame), url) {
                tell(self.page, PageEvent::Address(url.to_string()));
            }
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            tell(self.page, PageEvent::Title(title.map(CefString::to_string).unwrap_or_default()));
        }

        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: i32) {
            tell(self.page, PageEvent::Fullscreen(fullscreen == 1));
        }
    }
}

wrap_life_span_handler! {
    struct Life {
        page: PageId,
    }

    impl LifeSpanHandler {
        fn on_before_popup(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _popup_id: i32, target_url: Option<&CefString>, _target_frame_name: Option<&CefString>, _target_disposition: WindowOpenDisposition, user_gesture: i32,
            _popup_features: Option<&PopupFeatures>, _window_info: Option<&mut WindowInfo>, _client: Option<&mut Option<Client>>, _settings: Option<&mut BrowserSettings>, _extra_info: Option<&mut Option<DictionaryValue>>, _no_javascript_access: Option<&mut i32>) -> i32 {
            // The engine never opens a window. A click opens a tab, and anything else nothing.
            if let (1, Some(url)) = (user_gesture, target_url) {
                tell(self.page, PageEvent::Open(url.to_string()));
            }
            1
        }

        fn on_after_created(&self, _browser: Option<&mut Browser>) {
            born();
        }

        fn do_close(&self, _browser: Option<&mut Browser>) -> i32 {
            // The page closed itself. Its tab goes the usual way, because the engine would close the whole window.
            tell(self.page, PageEvent::Closed);
            1
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            died();
        }
    }
}

wrap_load_handler! {
    struct Loads {
        page: PageId,
    }

    impl LoadHandler {
        fn on_loading_state_change(&self, _browser: Option<&mut Browser>, is_loading: i32, can_go_back: i32, can_go_forward: i32) {
            tell(self.page, PageEvent::Loading { on: is_loading == 1, back: can_go_back == 1, forward: can_go_forward == 1 });
        }

        fn on_load_start(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, _transition_type: TransitionType) {
            if let (true, Some(browser)) = (is_main(&frame), browser) {
                tell(self.page, PageEvent::Loaded { secure: is_secure(browser) });
            }
        }

        fn on_load_error(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, error_code: Errorcode, error_text: Option<&CefString>, failed_url: Option<&CefString>) {
            if is_main(&frame) {
                let name = if error_code == Errorcode::ABORTED { "ERR_ABORTED".to_owned() } else { error_text.map(CefString::to_string).unwrap_or_default() };
                tell(self.page, PageEvent::Failed { name, url: failed_url.map(CefString::to_string).unwrap_or_default() });
            }
        }
    }
}

wrap_request_handler! {
    struct Requests {
        page: PageId,
    }

    impl RequestHandler {
        fn on_before_browse(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, request: Option<&mut Request>, user_gesture: i32, is_redirect: i32) -> i32 {
            if !is_main(&frame) {
                return 0;
            }
            let (Some(request), Some(host)) = (request, host()) else { return 1 };
            i32::from(!host.may_go(self.page, &text(&request.url()), user_gesture == 1 && is_redirect == 0))
        }

        fn on_open_urlfrom_tab(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, target_url: Option<&CefString>, _target_disposition: WindowOpenDisposition, user_gesture: i32) -> i32 {
            if let (1, Some(url)) = (user_gesture, target_url) {
                tell(self.page, PageEvent::Open(url.to_string()));
            }
            1
        }

        fn on_certificate_error(&self, _browser: Option<&mut Browser>, _cert_error: Errorcode, _request_url: Option<&CefString>, _ssl_info: Option<&mut Sslinfo>, _callback: Option<&mut Callback>) -> i32 {
            // Never passed over.
            0
        }

        fn on_render_process_terminated(&self, _browser: Option<&mut Browser>, _status: TerminationStatus, _error_code: i32, _error_string: Option<&CefString>) {
            tell(self.page, PageEvent::Crashed);
        }
    }
}

// Says no to everything, until Dust can ask.
wrap_permission_handler! {
    pub struct Permissions;

    impl PermissionHandler {
        fn on_request_media_access_permission(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _requesting_origin: Option<&CefString>, _requested_permissions: u32, callback: Option<&mut MediaAccessCallback>) -> i32 {
            if let Some(callback) = callback {
                callback.cancel();
            }
            1
        }

        fn on_show_permission_prompt(&self, _browser: Option<&mut Browser>, _prompt_id: u64, _requesting_origin: Option<&CefString>, _requested_permissions: u32, callback: Option<&mut PermissionPromptCallback>) -> i32 {
            if let Some(callback) = callback {
                callback.cont(PermissionRequestResult::DENY);
            }
            1
        }
    }
}

wrap_download_handler! {
    pub struct Downloads;

    impl DownloadHandler {
        fn can_download(&self, _browser: Option<&mut Browser>, _url: Option<&CefString>, _request_method: Option<&CefString>) -> i32 {
            0
        }
    }
}
