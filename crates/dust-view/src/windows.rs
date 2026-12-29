//! The Windows side of Dust View: a reusable WebView2 host component.
//!
//! The host owns the parent HWND and its UI message loop. Create and use
//! views on that window's COM apartment thread.
use std::path::Path;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{core::{HSTRING, Result}, Win32::Foundation::{E_POINTER, HWND, RECT}};

/// A hosted browser surface. Keep it alive while the parent window is alive.
pub struct DustView {
    controller: ICoreWebView2Controller,
    core: ICoreWebView2,
}

/// Create an environment asynchronously. The callback runs on the UI thread.
/// `loader_dir` is used by GNU builds to store the WebView2 loader.
pub fn create_environment(
    data_dir: &Path,
    loader_dir: &Path,
    done: impl Fn(Result<ICoreWebView2Environment>) + 'static,
) -> webview2_com::Result<()> {
    let data = data_dir.to_path_buf();
    let folder = loader_dir.to_path_buf();
    let options: ICoreWebView2EnvironmentOptions = CoreWebView2EnvironmentOptions::default().into();
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |error, env| {
        done(error.and_then(|()| env.ok_or_else(|| E_POINTER.into())));
        Ok(())
    }));
    loader::create(&folder, &data, &options, &handler).map_err(webview2_com::Error::WindowsError)
}

impl DustView {
    /// Create a view inside a host window. The callback receives the finished view.
    pub fn create(
        environment: &ICoreWebView2Environment,
        parent: HWND,
        done: impl Fn(Result<Self>) + 'static,
    ) -> Result<()> {
        unsafe {
            environment.CreateCoreWebView2Controller(
                parent,
                &CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |error, controller| {
                    let result = error.and_then(|()| controller.ok_or_else(|| E_POINTER.into()))
                        .and_then(|controller| {
                            let core = controller.CoreWebView2()?;
                            Ok(Self { controller, core })
                        });
                    done(result);
                    Ok(())
                })),
            )
        }
    }

    pub fn navigate(&self, url: &str) -> Result<()> {
        unsafe { self.core.Navigate(&HSTRING::from(url)) }
    }

    pub fn load_html(&self, html: &str) -> Result<()> {
        unsafe { self.core.NavigateToString(&HSTRING::from(html)) }
    }

    pub fn resize(&self, bounds: RECT) -> Result<()> {
        unsafe { self.controller.SetBounds(bounds) }
    }

    pub fn set_visible(&self, visible: bool) -> Result<()> {
        unsafe { self.controller.SetIsVisible(visible) }
    }

    pub fn go_back(&self) -> Result<()> {
        unsafe { self.core.GoBack() }
    }

    pub fn go_forward(&self) -> Result<()> {
        unsafe { self.core.GoForward() }
    }

    pub fn reload(&self) -> Result<()> {
        unsafe { self.core.Reload() }
    }

    /// Access WebView2 APIs that are outside this component's convenience API.
    pub fn core(&self) -> &ICoreWebView2 {
        &self.core
    }
}

impl Drop for DustView {
    fn drop(&mut self) {
        unsafe { let _ = self.controller.Close(); }
    }
}

