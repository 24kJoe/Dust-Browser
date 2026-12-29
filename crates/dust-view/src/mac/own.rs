//! Dust's own pages: their files, and the views that show them.

use super::{Own, OwnPages, born, bridge, died, host, text, window};
use cef::*;
use std::{borrow::Cow, sync::{Arc, atomic::{AtomicUsize, Ordering}}};

wrap_request_context_handler! {
    pub struct Ready {
        pages: OwnPages,
        background: u32,
    }

    impl RequestContextHandler {
        fn on_request_context_initialized(&self, request_context: Option<&mut RequestContext>) {
            let Some(context) = request_context else { return };
            context.register_scheme_handler_factory(Some(&"https".into()), Some(&self.pages.host.into()), Some(&mut Files::new(self.pages)));
            window::open(self.pages, self.background, context.clone());
        }
    }
}

// These two are called on the engine's threads for files, one after the other.
wrap_scheme_handler_factory! {
    struct Files {
        pages: OwnPages,
    }

    impl SchemeHandlerFactory {
        fn create(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _scheme_name: Option<&CefString>, request: Option<&mut Request>) -> Option<ResourceHandler> {
            let url = text(&request?.url());
            let found = url.strip_prefix(self.pages.origin).and_then(self.pages.find);
            Some(File::new(self.pages.headers, found, Arc::new(AtomicUsize::new(0))))
        }
    }
}

wrap_resource_handler! {
    struct File {
        headers: &'static [(&'static str, &'static str)],
        found: Option<(Cow<'static, [u8]>, &'static str)>,
        sent: Arc<AtomicUsize>,
    }

    impl ResourceHandler {
        fn open(&self, _request: Option<&mut Request>, handle_request: Option<&mut i32>, _callback: Option<&mut Callback>) -> i32 {
            if let Some(now) = handle_request {
                *now = 1;
            }
            1
        }

        fn response_headers(&self, response: Option<&mut Response>, response_length: Option<&mut i64>, _redirect_url: Option<&mut CefString>) {
            if let Some(response) = response {
                response.set_status(if self.found.is_some() { 200 } else { 404 });
                response.set_mime_type(Some(&self.found.as_ref().map_or("text/plain", |(_, kind)| kind).into()));
                response.set_charset(Some(&"utf-8".into()));
                for (name, value) in self.headers {
                    response.set_header_by_name(Some(&(*name).into()), Some(&(*value).into()), 1);
                }
            }
            if let Some(length) = response_length {
                *length = self.found.as_ref().map_or(0, |(body, _)| body.len() as i64);
            }
        }

        fn read(&self, data_out: *mut u8, bytes_to_read: i32, bytes_read: Option<&mut i32>, _callback: Option<&mut ResourceReadCallback>) -> i32 {
            let left = self.found.as_ref().map_or(&[][..], |(body, _)| &body[self.sent.load(Ordering::Relaxed)..]);
            let count = left.len().min(usize::try_from(bytes_to_read).unwrap_or(0));
            if let Some(read) = bytes_read {
                *read = count as i32;
            }
            if count == 0 || data_out.is_null() {
                return 0;
            }
            // SAFETY: The engine gives room for `bytes_to_read` bytes, and `count` is no more than that and than what is left.
            unsafe { std::ptr::copy_nonoverlapping(left.as_ptr(), data_out, count) };
            self.sent.fetch_add(count, Ordering::Relaxed);
            1
        }
    }
}

// The views of Dust's own pages. Nothing but those pages ever loads in them.
wrap_client! {
    pub struct OwnClient {
        own: Own,
        origin: &'static str,
    }

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(OwnLife::new())
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(OwnRequests::new(self.own, self.origin))
        }

        fn drag_handler(&self) -> Option<DragHandler> {
            (self.own == Own::Window).then(Regions::new)
        }

        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(super::page::Permissions::new())
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(super::page::Downloads::new())
        }

        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(NoMenu::new())
        }

        fn on_process_message_received(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, source_process: ProcessId, message: Option<&mut ProcessMessage>) -> i32 {
            let (Some(frame), Some(message)) = (frame, message) else { return 0 };
            if source_process != ProcessId::RENDERER || !bridge::is_own(frame, self.origin) {
                return 0;
            }
            if let (Some(said), Some(host)) = (bridge::read(message), host()) {
                host.heard(self.own, &said);
            }
            1
        }
    }
}

wrap_life_span_handler! {
    struct OwnLife;

    impl LifeSpanHandler {
        fn on_before_popup(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _popup_id: i32, _target_url: Option<&CefString>, _target_frame_name: Option<&CefString>, _target_disposition: WindowOpenDisposition, _user_gesture: i32,
            _popup_features: Option<&PopupFeatures>, _window_info: Option<&mut WindowInfo>, _client: Option<&mut Option<Client>>, _settings: Option<&mut BrowserSettings>, _extra_info: Option<&mut Option<DictionaryValue>>, _no_javascript_access: Option<&mut i32>) -> i32 {
            1
        }

        fn on_after_created(&self, _browser: Option<&mut Browser>) {
            born();
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            died();
        }
    }
}

wrap_request_handler! {
    struct OwnRequests {
        own: Own,
        origin: &'static str,
    }

    impl RequestHandler {
        fn on_before_browse(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, request: Option<&mut Request>, _user_gesture: i32, _is_redirect: i32) -> i32 {
            i32::from(!request.is_some_and(|r| text(&r.url()).starts_with(self.origin)))
        }

        fn on_render_process_terminated(&self, browser: Option<&mut Browser>, _status: TerminationStatus, _error_code: i32, _error_string: Option<&CefString>) {
            // Without its toolbar the window is of no use, so it starts again. It asks for everything it shows by itself.
            if let Some(browser) = browser.cloned() {
                super::later(move || browser.reload());
            }
        }
    }
}

wrap_drag_handler! {
    struct Regions;

    impl DragHandler {
        fn on_draggable_regions_changed(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, regions: Option<&[DraggableRegion]>) {
            window::drag_by(regions);
        }
    }
}

// Dust's own pages have menus of their own.
wrap_context_menu_handler! {
    struct NoMenu;

    impl ContextMenuHandler {
        fn on_before_context_menu(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, _params: Option<&mut ContextMenuParams>, model: Option<&mut MenuModel>) {
            if let Some(model) = model {
                model.clear();
            }
        }
    }
}
