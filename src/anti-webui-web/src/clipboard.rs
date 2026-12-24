//! The clipboard. The browser hands over what is pasted with an event of its own; reading it any
//! other way asks the user first.

use crate::page::{deliver, with_ctx};
use crate::{listen, window};
use anti_webui_core::event::{ClipboardKind, WindowEvent};
use wasm_bindgen_futures::JsFuture;
use web_sys::ClipboardEvent;

#[derive(Default)]
pub struct Clipboard {
    /// What was selected last, as there is no such clipboard in browsers.
    primary: String,
    /// What was copied last from here.
    copied: String,
    /// The UI wants what is pasted, once the browser hands it over.
    wants_paste: bool,
}

impl Clipboard {
    pub fn set(&mut self, kind: ClipboardKind, text: String) {
        if kind == ClipboardKind::Primary {
            self.primary = text;
            return;
        }
        self.copied = text.clone();
        // It is only there on `https` pages and on this computer.
        let navigator = window().navigator();
        let there = js_sys::Reflect::get(&navigator, &"clipboard".into());
        if there.is_ok_and(|c| !c.is_undefined()) {
            let done = navigator.clipboard().write_text(&text);
            wasm_bindgen_futures::spawn_local(async move {
                if JsFuture::from(done).await.is_err() {
                    log::warn!("the browser doesn't allow copying");
                }
            });
        } else {
            // The `copy` event of the key that led here takes `copied`.
            log::debug!("no clipboard but for the keys of the browser");
        }
    }

    pub fn paste(&mut self, kind: ClipboardKind) {
        if kind == ClipboardKind::Primary {
            let text = self.primary.clone();
            // Not now: the UI is still at what led to it.
            wasm_bindgen_futures::spawn_local(async move {
                deliver(WindowEvent::Paste { kind, text });
            });
            return;
        }
        // With the key for it, the event comes right after. From a menu it doesn't.
        self.wants_paste = true;
        wasm_bindgen_futures::spawn_local(async move {
            let soon = js_sys::Promise::new(&mut |done, _| {
                let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, 30);
            });
            let _ = JsFuture::from(soon).await;
            let asks = with_ctx(|ctx| std::mem::take(&mut ctx.clipboard.wants_paste));
            if asks == Some(true) {
                read().await;
            }
        });
    }
}

async fn read() {
    let navigator = window().navigator();
    let there = js_sys::Reflect::get(&navigator, &"clipboard".into());
    if !there.is_ok_and(|c| !c.is_undefined()) {
        return log::warn!("the clipboard can be read only on https pages");
    }
    match JsFuture::from(navigator.clipboard().read_text()).await {
        Ok(text) => deliver(WindowEvent::Paste {
            kind: ClipboardKind::Clipboard,
            text: text.as_string().unwrap_or_default(),
        }),
        Err(_) => log::warn!("the browser doesn't allow pasting"),
    }
}

pub fn listen_to() {
    let document = crate::document();
    listen(&document, "paste", |e: ClipboardEvent| {
        e.prevent_default();
        let wants = with_ctx(|ctx| std::mem::take(&mut ctx.clipboard.wants_paste));
        if wants != Some(true) {
            return;
        }
        let text = e
            .clipboard_data()
            .and_then(|d| d.get_data("text/plain").ok());
        deliver(WindowEvent::Paste {
            kind: ClipboardKind::Clipboard,
            text: text.unwrap_or_default(),
        });
    });
    for name in ["copy", "cut"] {
        listen(&document, name, |e: ClipboardEvent| {
            e.prevent_default();
            let copied = with_ctx(|ctx| ctx.clipboard.copied.clone());
            if let (Some(text), Some(data)) = (copied, e.clipboard_data())
                && !text.is_empty()
            {
                let _ = data.set_data("text/plain", &text);
            }
        });
    }
}
