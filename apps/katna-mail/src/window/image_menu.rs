// SPDX-License-Identifier: GPL-3.0-or-later

//! The right-click menu of a picture in an open mail: Open image (in
//! Katna's picture viewer), Save image as…, Copy image and, for a picture
//! from the web, Copy image address. It works on pictures the mail
//! carries (`cid:` and `data:`) and on web pictures once they are shown;
//! a picture still hidden or loading has nothing to save, so it gets no
//! menu.

use std::sync::Arc;

use gpui::{
    AnyElement, ClipboardItem, Context, MouseButton, MouseDownEvent, Pixels, Point, Window,
    deferred, div, prelude::*,
};
use katna_i18n::tr;
use katna_ui::{anchored, px};

use super::MailWindow;
use super::attachments::{Item, safe_name};
use crate::theme::Theme;
use crate::widgets::{menu, menu_item_icon};

const MENU_WIDTH: f32 = 240.0;
/// Room the menu keeps from the window's edges.
const MARGIN: f32 = 8.0;

/// A picture shown in a mail, as the menu acts on it.
#[derive(Clone)]
pub(super) struct Picture {
    pub image: Arc<gpui::Image>,
    /// The file name to save it as, with an extension that fits it.
    pub name: String,
    /// Where it came from, for a picture from the web.
    pub url: Option<String>,
}

impl Picture {
    /// `image` with a file name from, in turn: the name the mail gives it,
    /// the last part of its web address, its description, else "image".
    pub(super) fn new(
        image: Arc<gpui::Image>,
        given: Option<&str>,
        url: Option<&str>,
        alt: &str,
    ) -> Self {
        let from_url = url.and_then(url_name);
        let stem = given
            .map(str::to_owned)
            .or(from_url)
            .or_else(|| (!alt.trim().is_empty()).then(|| alt.trim().to_owned()))
            .unwrap_or_else(|| "image".to_owned());
        let name = with_extension(&stem, image.format().extension());
        Self {
            image,
            name: safe_name(&name),
            url: url.map(str::to_owned),
        }
    }

    fn mime(&self) -> &'static str {
        self.image.format().mime_type()
    }
}

/// The last part of a web address's path, decoded, if it names a file.
fn url_name(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?;
    let after_host = path.split_once("://").map_or(path, |(_, rest)| rest);
    let (_, path) = after_host.split_once('/')?;
    let last = path.rsplit('/').next()?.trim();
    let decoded = percent_decode(last);
    (!decoded.is_empty() && decoded.contains('.')).then_some(decoded)
}

/// `%xx` escapes undone; an address that does not decode to UTF-8 is kept
/// as written.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = text.get(i + 1..i + 3)
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// `name` ending in `.ext`: kept when it already does (`.jpeg` counts as
/// `.jpg`), else the extension it has (if any) is replaced.
fn with_extension(name: &str, ext: &str) -> String {
    let name = name.trim();
    if let Some((stem, have)) = name.rsplit_once('.') {
        let same =
            have.eq_ignore_ascii_case(ext) || (ext == "jpg" && have.eq_ignore_ascii_case("jpeg"));
        if same && !stem.is_empty() {
            return name.to_owned();
        }
        // A short, plain tail is an extension (a sender's wrong one);
        // anything else is part of the name ("Q3 v2.1 plan").
        let extension =
            (1..=4).contains(&have.len()) && have.chars().all(|c| c.is_ascii_alphanumeric());
        if extension && !stem.is_empty() {
            return format!("{stem}.{ext}");
        }
    }
    format!("{name}.{ext}")
}

/// The open menu.
pub(super) struct ImageMenu {
    at: Point<Pixels>,
    picture: Picture,
}

#[derive(Clone, Copy)]
enum Act {
    Open,
    Save,
    Copy,
    CopyAddress,
}

impl MailWindow {
    /// Opens the menu of `picture` where the pointer is.
    pub(super) fn open_image_menu(
        &mut self,
        picture: Picture,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        // One menu at a time: a text menu left open closes.
        self.text.menu = None;
        self.image_menu = Some(ImageMenu { at, picture });
        cx.notify();
    }

    fn image_act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ImageMenu { picture, .. }) = self.image_menu.take() else {
            return;
        };
        cx.notify();
        match act {
            Act::Open => self.open_picture(picture, window, cx),
            Act::Save => {
                let file = katna_render::AttachmentFile {
                    name: picture.name.clone(),
                    mime: picture.mime().to_owned(),
                    bytes: picture.image.bytes().to_vec(),
                };
                self.save_attachment(Arc::new(file), cx);
            }
            Act::Copy => cx.write_to_clipboard(ClipboardItem::new_image(&picture.image)),
            Act::CopyAddress => {
                if let Some(url) = picture.url {
                    cx.write_to_clipboard(ClipboardItem::new_string(url));
                }
            }
        }
    }

    /// Shows `picture` in the viewer attachments open in, alone.
    fn open_picture(&mut self, picture: Picture, window: &mut Window, cx: &mut Context<Self>) {
        let mime = picture.mime().to_owned();
        let bytes = picture.image.bytes().to_vec();
        let item = Item {
            index: 0,
            size: bytes.len() as u64,
            kind: katna_preview::kind(&mime, &picture.name),
            risky: false,
            name: picture.name.clone(),
        };
        // The viewer reads files out of a message: hand it one that
        // carries only this picture, as the Files page does for a drive
        // file.
        let raw = crate::outgoing::build(&crate::outgoing::Outgoing {
            subject: picture.name.clone(),
            attachments: vec![crate::outgoing::Part {
                name: picture.name,
                mime,
                data: Arc::new(bytes),
                content_id: None,
            }],
            ..Default::default()
        });
        self.show_viewer(Arc::new(raw), false, vec![item], 0, None, window, cx);
    }

    /// The menu, when open.
    pub(super) fn render_image_menu(
        &self,
        th: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.image_menu.as_ref()?;
        let item = |id: &'static str, icon: &str, label: String, act: Act| {
            menu_item_icon(id, icon, &label, th)
                .on_click(cx.listener(move |this, _, window, cx| this.image_act(act, window, cx)))
        };
        let list = menu(th)
            .w(px(MENU_WIDTH))
            .child(item("image-open", "image", tr!("image-open"), Act::Open))
            .child(item("image-save", "download", tr!("image-save"), Act::Save))
            .child(item("image-copy", "copy", tr!("image-copy"), Act::Copy))
            .when(open.picture.url.is_some(), |d| {
                d.child(item(
                    "image-copy-address",
                    "link",
                    tr!("image-copy-address"),
                    Act::CopyAddress,
                ))
            });
        let close = || {
            cx.listener(|this: &mut Self, _: &MouseDownEvent, _, cx| {
                this.image_menu = None;
                cx.notify();
            })
        };
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(
                    deferred(
                        div()
                            .id("image-menu-scrim")
                            .absolute()
                            .top(px(-2000.0))
                            .left(px(-4000.0))
                            .w(px(8000.0))
                            .h(px(6000.0))
                            .occlude()
                            .on_mouse_down(MouseButton::Left, close())
                            .on_mouse_down(MouseButton::Right, close()),
                    )
                    .with_priority(3),
                )
                .child(
                    deferred(
                        anchored()
                            .position(open.at)
                            .snap_to_window_with_margin(px(MARGIN))
                            .child(div().occlude().child(list)),
                    )
                    .with_priority(4),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_the_web_address() {
        assert_eq!(
            url_name("https://img.example/a/b/Weekly%20plan.png?x=1").as_deref(),
            Some("Weekly plan.png")
        );
        assert_eq!(url_name("https://img.example/"), None);
        assert_eq!(url_name("https://img.example/track/12345"), None);
    }

    #[test]
    fn names_end_in_the_picture_s_own_extension() {
        assert_eq!(with_extension("image001.png", "png"), "image001.png");
        assert_eq!(with_extension("photo.JPEG", "jpg"), "photo.JPEG");
        assert_eq!(with_extension("logo.gif", "png"), "logo.png");
        assert_eq!(with_extension("Weekly plan", "png"), "Weekly plan.png");
        assert_eq!(
            with_extension("Q3 v2.1 final plan", "png"),
            "Q3 v2.1 final plan.png"
        );
    }
}
