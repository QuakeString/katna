// SPDX-License-Identifier: GPL-3.0-or-later

//! Draws an HTML message ([`katna_render::html::Document`]) with GPUI
//! elements: boxes become flex boxes, table rows become rows of cells,
//! paragraphs become styled text with clickable links.
//!
//! A link's text can say anything, so the address a link really opens
//! shows at the foot of the reading pane while the pointer is on it, as
//! in a browser ([`link_status`]): its host stands out, and a host in
//! another script shows as the punycode the network sees.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, FontStyle, FontWeight, HighlightStyle, InteractiveText, MouseButton,
    ObjectFit, SharedString, StrikethroughStyle, StyledText, UnderlineStyle, WeakEntity, div, img,
    prelude::*, relative, rgba,
};
use katna_render::html::{
    Align, Block, BoxBlock, BoxKind, Document, Image, ImageKind, ImageSource, Inline, Length,
    TextBlock,
};
use katna_ui::{Direction, directed, px};

use super::MailWindow;
use super::dark::Dark;
use super::image_menu::Picture;
use super::remote::{Fetch, MailImage, svg_key};
use super::select::Pieces;
use crate::theme::Theme;
use crate::widgets::{ScaledEdge, icon};

/// Mail is written for browsers, where normal text is 16 CSS pixels; the
/// app's body text is 14.
const SCALE: f32 = 14.0 / 16.0;

/// Most remote images one message loads: a message naming thousands would
/// have the daemon open thousands of connections at once.
pub(super) const MAX_REMOTE_IMAGES: usize = 200;
/// Most SVG pictures carried in one message that are drawn.
const MAX_DRAWN_SVGS: usize = 100;

/// Draws designed HTML (a signature from a layout, pasted or imported) in
/// an editor, as the reading pane would: colors as sent, pictures from the
/// block. Laid out once per block.
pub(super) fn html_view(th: Theme) -> katna_ui::rich::HtmlView {
    let laid: RefCell<Vec<(Arc<str>, Rc<Document>)>> = RefCell::default();
    Rc::new(move |block, _width, _cx| {
        let found = laid
            .borrow()
            .iter()
            .find(|(html, _)| Arc::ptr_eq(html, &block.html))
            .map(|(_, doc)| doc.clone());
        let doc = found.unwrap_or_else(|| {
            let doc = Rc::new(designed_document(block));
            let mut laid = laid.borrow_mut();
            // Only the few blocks being edited are kept.
            if laid.len() >= 4 {
                laid.remove(0);
            }
            laid.push((block.html.clone(), doc.clone()));
            doc
        });
        designed(&th, &doc)
    })
}

/// Designed HTML laid out, its `cid:katna-N` pictures from the block.
pub(super) fn designed_document(block: &katna_ui::rich::HtmlBlock) -> Document {
    katna_render::html::document(&block.html, &|cid| {
        let n: usize = cid.strip_prefix("katna-")?.parse().ok()?;
        let image = block.images.get(n)?;
        Some(Arc::from(image.data.as_slice()))
    })
}

/// A laid out designed block drawn in place: in its own colors in a
/// light theme, remapped as mail is in a dark one.
pub(super) fn designed(th: &Theme, doc: &Document) -> AnyElement {
    let (images, drawn) = (HashMap::new(), HashMap::new());
    let mut painter = Painter::new(
        th,
        &images,
        &drawn,
        None,
        false,
        None,
        true,
        Pieces::alone(th),
    );
    painter.bare = true;
    painter.document(doc)
}

/// Where the reading pane learns which link is under the pointer.
#[derive(Clone)]
pub(super) struct Links {
    pub window: WeakEntity<MailWindow>,
    /// The conversation ([`HoveredLink::conversation`]) and the place of
    /// the message in it.
    pub conversation: usize,
    pub part: usize,
    /// Its sender failed the provider's checks: a link asks before it
    /// opens.
    pub careful: bool,
}

/// The link under the pointer in the reading pane.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct HoveredLink {
    /// Which drawn link: conversation, message and element.
    owner: (usize, usize, usize),
    pub url: String,
}

impl HoveredLink {
    /// The conversation it is in, so it goes when another one opens.
    pub(super) fn conversation(&self) -> usize {
        self.owner.0
    }
}

impl Links {
    /// Opens `url`, clicked at `at`, or asks first in careful mail.
    fn open(&self, url: &str, at: gpui::Point<gpui::Pixels>, cx: &mut App) {
        if !self.careful {
            cx.open_url(url);
            return;
        }
        let url = url.to_owned();
        self.window
            .update(cx, |this, cx| this.ask_link(url, at, cx))
            .ok();
    }

    /// The pointer is on link `element` (to `url`), or left it (`None`).
    fn hover(&self, element: usize, url: Option<String>, cx: &mut App) {
        let owner = (self.conversation, self.part, element);
        self.window
            .update(cx, |this, cx| {
                let next = match url {
                    Some(url) => Some(HoveredLink { owner, url }),
                    // Another link took over already.
                    None if this.hovered_link.as_ref().is_some_and(|h| h.owner != owner) => {
                        return;
                    }
                    None => None,
                };
                if this.hovered_link != next {
                    this.hovered_link = next;
                    cx.notify();
                }
            })
            .ok();
    }
}

/// Text colors for a message page.
#[derive(Clone, Copy)]
struct Ink {
    text: u32,
    link: u32,
    faint: u32,
    rule: u32,
    quote: u32,
}

pub(super) struct Painter<'a> {
    ink: Ink,
    th: &'a Theme,
    /// Remote images fetched so far, by URL.
    images: &'a HashMap<String, Fetch>,
    /// SVG pictures of the message drawn so far ([`svg_key`]).
    drawn: &'a HashMap<usize, (Arc<[u8]>, Fetch)>,
    /// Where the address of the link under the pointer goes.
    links: Option<Links>,
    /// Remote images may be drawn (the user allowed them).
    remote: bool,
    mono: Option<SharedString>,
    next_id: usize,
    /// Set in a dark theme: the message's colors are remapped.
    dark: Option<Dark>,
    /// The background under what is being drawn, as drawn.
    bg: u32,
    /// Its text, selectable.
    pieces: Pieces,
    /// Drawn in place, without a page's edge around it (a designed
    /// signature in an editor).
    bare: bool,
    /// The direction the box being drawn is laid out in.
    dir: Direction,
}

impl<'a> Painter<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        th: &'a Theme,
        images: &'a HashMap<String, Fetch>,
        drawn: &'a HashMap<usize, (Arc<[u8]>, Fetch)>,
        links: Option<Links>,
        remote: bool,
        mono: Option<SharedString>,
        dark_mail: bool,
        pieces: Pieces,
    ) -> Self {
        Self {
            ink: Ink {
                text: th.text,
                link: th.accent,
                faint: th.text_faint,
                rule: th.divider,
                quote: th.divider,
            },
            th,
            images,
            drawn,
            links,
            remote,
            mono,
            next_id: 0,
            // Without `dark_mail`, mail keeps its colors, as in a light theme.
            dark: (th.dark && dark_mail).then(|| Dark::new(th.surface)),
            bg: th.surface,
            pieces,
            bare: false,
            dir: Direction::Ltr,
        }
    }

    /// A background color as drawn.
    fn fill(&self, color: u32) -> u32 {
        match &self.dark {
            Some(dark) => dark.background(color),
            None => color,
        }
    }

    /// A text color as drawn on `bg`.
    fn ink_on(&self, color: u32, bg: u32) -> u32 {
        match &self.dark {
            Some(dark) => dark.text(color, bg),
            None => color,
        }
    }

    /// Makes `color` (as drawn) the background of what follows, unless it
    /// is too faint to count; returns the one to restore.
    fn enter(&mut self, color: u32) -> u32 {
        let outer = self.bg;
        if color & 0xff >= 0x80 {
            self.bg = color;
        }
        outer
    }

    /// The whole message. In a light theme a message that sets its own
    /// colors is drawn on its own page, as its sender meant; in a dark theme
    /// its colors are remapped to dark ones ([`Dark`]).
    pub(super) fn document(mut self, doc: &Document) -> AnyElement {
        let page = if self.dark.is_some() {
            doc.background.map(|bg| self.fill(bg))
        } else if doc.styled || doc.background.is_some() {
            self.ink = Ink {
                text: 0x222222ff,
                link: 0x1a0dabff,
                faint: 0x5f6368ff,
                rule: 0xdadce0ff,
                quote: 0xccccccff,
            };
            Some(doc.background.unwrap_or(0xffffffff))
        } else {
            None
        };
        if let Some(page) = page {
            self.enter(page);
        }
        // Mail reads left to right unless it says otherwise, as in a
        // browser, whatever the window's direction.
        self.dir = doc.dir.unwrap_or_default();
        let children = self.blocks(&doc.blocks);
        directed(div(), Some(self.dir))
            .w_full()
            .flex()
            .flex_col()
            .text_color(rgba(self.ink.text))
            .when_some(page, |d, page| {
                d.bg(rgba(page)).when(!self.bare, |d| {
                    d.rounded(px(8.0)).p(px(8.0)).when(!self.th.dark, |d| {
                        d.border_1().border_color(rgba(self.th.outline))
                    })
                })
            })
            .children(children)
            .into_any_element()
    }

    fn id(&mut self) -> usize {
        self.next_id += 1;
        self.next_id
    }

    fn blocks(&mut self, blocks: &[Block]) -> Vec<AnyElement> {
        blocks.iter().map(|b| self.block(b)).collect()
    }

    fn block(&mut self, block: &Block) -> AnyElement {
        match block {
            Block::Rule => div()
                .my(px(8.0))
                .h(px(1.0))
                .bg(rgba(self.ink.rule))
                .into_any_element(),
            Block::Text(text) => self.paragraph(text),
            Block::Box(b) => self.boxed(b, false),
        }
    }

    /// A box; `cell` when it is a cell of a table row.
    fn boxed(&mut self, b: &BoxBlock, cell: bool) -> AnyElement {
        let s = &b.style;
        let outer_dir = self.dir;
        self.dir = s.dir.unwrap_or(outer_dir);
        let rtl = self.dir.is_rtl();
        let [top, mut right, bottom, mut left] = s.padding.map(|p| px(p.min(96.0)));
        // Mail's padding and borders are left and right as drawn; a
        // right-to-left box takes GPUI's `pl` and `border_l` as its start,
        // on the right.
        if rtl {
            std::mem::swap(&mut left, &mut right);
        }
        let background = s.background.map(|bg| self.fill(bg));
        let outer = self.enter(background.unwrap_or(0));
        let children: Vec<AnyElement> = match &b.kind {
            BoxKind::Row => b.children.iter().map(|c| self.cell(c)).collect(),
            _ => self.blocks(&b.children),
        };
        self.bg = outer;
        self.dir = outer_dir;
        let mut d = directed(div(), s.dir)
            .min_w_0()
            .flex()
            .pt(top)
            .pr(right)
            .pb(bottom)
            .pl(left)
            .mt(px(s.margin[0].min(64.0) * SCALE))
            .mb(px(s.margin[1].min(64.0) * SCALE));
        d = match &b.kind {
            // Cells that only ask for room for their longest word go
            // under each other when they cannot all fit, as a two
            // column signature does on a phone, rather than be cut off.
            BoxKind::Row if b.children.iter().all(free_width) => {
                d.flex_row().flex_wrap().items_start()
            }
            BoxKind::Row => d.flex_row().items_start(),
            _ => d.flex_col(),
        };
        if let Some(bg) = background {
            d = d.bg(rgba(bg));
        }
        if let Some((width, color)) = s.border {
            d = if width <= 1.5 {
                d.border_1()
            } else if width <= 3.0 {
                d.border_px(2.0)
            } else {
                d.border_px(4.0)
            }
            .border_color(rgba(self.fill(color)));
        } else if let Some((_, color)) = s
            .border_top
            .or(s.border_bottom)
            .or(s.border_left)
            .or(s.border_right)
        {
            // Dividers along some edges.
            let edge = |side: Option<(f32, u32)>| {
                side.map(|(w, _)| gpui::AbsoluteLength::from(px(w.clamp(1.0, 4.0).round())))
            };
            let edges = &mut d.style().border_widths;
            edges.top = edge(s.border_top);
            edges.bottom = edge(s.border_bottom);
            let (start, end) = if rtl {
                (s.border_right, s.border_left)
            } else {
                (s.border_left, s.border_right)
            };
            edges.left = edge(start);
            edges.right = edge(end);
            d = d.border_color(rgba(self.fill(color)));
        }
        if s.radius > 0.0 {
            d = d.rounded(px(s.radius.min(48.0)));
        }
        if !cell {
            match s.width {
                // A preferred width that gives way in a narrow pane.
                Some(Length::Px(w)) => d = d.w_full().max_w(px(w)),
                Some(Length::Percent(p)) => d = d.w(relative(p.min(1.0))),
                // As wide as what holds it, as a block is in a browser.
                None if !s.center && !s.inline => d = d.w_full(),
                None => {}
            }
        } else {
            d = d.w_full();
        }
        if let Some(max) = s.max_width {
            d = d.max_w(px(max));
        }
        if s.center {
            d = d.mx_auto();
        }
        if s.inline {
            // A button: as wide as its text, placed in its own line.
            let line = div().w_full().flex().flex_row();
            let line = match s.align {
                Align::Start => line,
                Align::Center => line.justify_center(),
                Align::End => line.justify_end(),
            };
            return line
                .child(
                    d.flex_none()
                        .max_w_full()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .children(children),
                )
                .into_any_element();
        }
        match &b.kind {
            BoxKind::Quote => d
                .border_l_2()
                .border_color(rgba(self.ink.quote))
                .text_color(rgba(self.ink.faint))
                .children(children)
                .into_any_element(),
            BoxKind::ListItem(marker) => directed(div(), s.dir)
                .flex()
                .flex_row()
                .min_w_0()
                .child(
                    div()
                        .flex_none()
                        .w(px(28.0))
                        .pr(px(6.0))
                        .flex()
                        .justify_end()
                        .child(SharedString::from(marker.clone())),
                )
                .child(d.flex_1().children(children))
                .into_any_element(),
            _ => d.children(children).into_any_element(),
        }
    }

    /// A cell of a table row: its width becomes its share of the row.
    fn cell(&mut self, block: &Block) -> AnyElement {
        let Block::Box(b) = block else {
            return self.block(block);
        };
        let el = self.boxed(b, true);
        // Never narrower than its longest word, as in a browser.
        let min = b.style.min_width;
        let d = div()
            .when(min > 0.0, |d| d.min_w(px(min.ceil())))
            .when(min <= 0.0, |d| d.min_w_0())
            .flex()
            .flex_col();
        match b.style.width {
            Some(Length::Px(w)) => d.flex_basis(px(w)).flex_shrink(1.0),
            Some(Length::Percent(p)) => d.flex_basis(relative(p.min(1.0))).flex_shrink(1.0),
            None => d.flex_1(),
        }
        .child(el)
        .into_any_element()
    }

    fn paragraph(&mut self, t: &TextBlock) -> AnyElement {
        // Runs of text between images become one styled text each.
        let mut pieces: Vec<AnyElement> = Vec::new();
        let mut run_start = 0;
        let mut has_image = false;
        for (ix, inline) in t.inlines.iter().enumerate() {
            if let Inline::Image(image) = inline {
                has_image = true;
                if run_start < ix {
                    pieces.push(self.text(&t.inlines[run_start..ix], t));
                }
                pieces.push(self.image(image));
                run_start = ix + 1;
            }
        }
        if run_start < t.inlines.len() {
            pieces.push(self.text(&t.inlines[run_start..], t));
        }
        // Each paragraph reads its own way (`TextBlock::dir`), its
        // alignment from that side.
        let dir = t.dir.filter(|&d| d != self.dir);
        if !has_image && pieces.len() == 1 {
            let only = pieces.pop().expect("one piece");
            return align(directed(div(), dir).w_full(), t.align)
                .child(only)
                .into_any_element();
        }
        let row = directed(div(), dir)
            .w_full()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_end();
        match t.align {
            Align::Start => row,
            Align::Center => row.justify_center(),
            Align::End => row.justify_end(),
        }
        .children(pieces)
        .into_any_element()
    }

    /// Consecutive text runs of a paragraph.
    fn text(&mut self, inlines: &[Inline], t: &TextBlock) -> AnyElement {
        let mut text = String::new();
        let mut highlights = Vec::new();
        let mut links: Vec<(std::ops::Range<usize>, String)> = Vec::new();
        let mut size: f32 = 0.0;
        let mut all_mono = true;
        for inline in inlines {
            let Inline::Text(run) = inline else {
                continue;
            };
            let start = text.len();
            if t.preformatted {
                text.push_str(&run.text);
            } else {
                // Long lines of `&nbsp;` and such still wrap. Replaced run
                // by run, so the ranges below match the text drawn.
                text.push_str(&run.text.replace('\u{a0}', " "));
            }
            let range = start..text.len();
            let st = &run.style;
            size = size.max(st.size);
            all_mono &= st.monospace;
            let background = st.background.map(|c| self.fill(c));
            let under = background.filter(|c| c & 0xff >= 0x80).unwrap_or(self.bg);
            let color = match st.color {
                Some(c) => Some(self.ink_on(c, under)),
                None => st.link.as_ref().map(|_| self.ink.link),
            };
            let style = HighlightStyle {
                color: color.map(|c| rgba(c).into()),
                font_weight: st.bold.then_some(FontWeight::BOLD),
                font_style: st.italic.then_some(FontStyle::Italic),
                background_color: background.map(|c| rgba(c).into()),
                underline: st.underline.then(|| UnderlineStyle {
                    thickness: px(1.0),
                    color: None,
                    wavy: false,
                }),
                strikethrough: st.strike.then(|| StrikethroughStyle {
                    thickness: px(1.0),
                    color: None,
                }),
                fade_out: None,
            };
            if style != HighlightStyle::default() {
                highlights.push((range.clone(), style));
            }
            if let Some(link) = &st.link {
                match links.last_mut() {
                    Some((last, url)) if last.end == range.start && url == link => {
                        last.end = range.end;
                    }
                    _ => links.push((range, link.clone())),
                }
            }
        }
        let size = if size > 0.0 { size } else { 16.0 };
        // Scaled like the app's text, but small print stays readable.
        let size = (size * SCALE).max(size.min(11.0));
        let (styled, holder) = self.pieces.piece(SharedString::from(text), highlights);
        let holder = holder
            .min_w_0()
            .text_size(px(size))
            .line_height(relative(1.45))
            .when(all_mono, |d| match &self.mono {
                Some(mono) => d.font_family(mono.clone()),
                None => d,
            });
        if links.is_empty() {
            return holder.child(styled).into_any_element();
        }
        let id = self.id();
        linked_text(holder, styled, links, id, self.links.clone())
    }

    fn image(&mut self, image: &Image) -> AnyElement {
        let width = match image.width {
            Some(Length::Px(w)) => Some(w),
            _ => None,
        };
        let full = matches!(image.width, Some(Length::Percent(p)) if p >= 0.99);
        let source: Option<MailImage> = match &image.source {
            // SVG is drawn to a bitmap first (`remote::mail_image`).
            ImageSource::Data { kind, bytes } => match format(*kind) {
                Some(format) => Some(MailImage {
                    image: Arc::new(gpui::Image::from_bytes(format, bytes.to_vec())),
                    size: None,
                }),
                None => match self.drawn.get(&svg_key(bytes)) {
                    Some((_, Fetch::Ready(image))) => Some(image.clone()),
                    _ => None,
                },
            },
            ImageSource::Remote(url) if self.remote => match self.images.get(url) {
                Some(Fetch::Ready(image)) => Some(image.clone()),
                _ => None,
            },
            ImageSource::Remote(_) => None,
        };
        // What a right-click on it offers to open, save or copy.
        let picture = source.as_ref().map(|source| {
            let url = match &image.source {
                ImageSource::Remote(url) => Some(url.as_str()),
                ImageSource::Data { .. } => None,
            };
            Picture::new(source.image.clone(), image.name.as_deref(), url, &image.alt)
        });
        let el = match source {
            Some(source) => {
                let mut el = img(source.image)
                    .max_w_full()
                    .object_fit(ObjectFit::Contain);
                // An SVG drawn at twice its size shows at its own size,
                // unless the message gives one.
                if let Some((w, _)) = source
                    .size
                    .filter(|_| width.is_none() && image.height.is_none())
                {
                    el = el.w(px(w));
                }
                if let Some(w) = width {
                    el = el.w(px(w));
                }
                if let Some(h) = image.height {
                    el = el.h(px(h));
                }
                if full {
                    el = el.w_full();
                }
                el.into_any_element()
            }
            None => self.missing_image(image, width),
        };
        let el = match (picture, &self.links) {
            (Some(picture), Some(links)) => {
                let window = links.window.clone();
                div()
                    .max_w_full()
                    .on_mouse_down(MouseButton::Right, move |event, _, cx| {
                        cx.stop_propagation();
                        let picture = picture.clone();
                        window
                            .update(cx, |this, cx| {
                                this.open_image_menu(picture, event.position, cx)
                            })
                            .ok();
                    })
                    .child(el)
                    .into_any_element()
            }
            _ => el,
        };
        match &image.link {
            Some(link) => {
                let id = self.id();
                let hover = self.links.clone();
                let shown = link.clone();
                let link = link.clone();
                div()
                    .id(("rich-image", id))
                    .max_w_full()
                    .cursor_pointer()
                    .on_click({
                        let hover = hover.clone();
                        move |event, _, cx| match &hover {
                            Some(links) => links.open(&link, event.position(), cx),
                            None => cx.open_url(&link),
                        }
                    })
                    .when_some(hover, |d, hover| {
                        d.on_hover(move |hovered, _, cx| {
                            hover.hover(id, hovered.then(|| shown.clone()), cx);
                        })
                    })
                    .child(el)
                    .into_any_element()
            }
            None => el,
        }
    }

    /// Where a remote image goes while it is hidden or loading: a quiet
    /// frame of its size with its description.
    fn missing_image(&self, image: &Image, width: Option<f32>) -> AnyElement {
        let full = matches!(image.width, Some(Length::Percent(p)) if p >= 0.99);
        let big =
            (full || width.is_some_and(|w| w >= 48.0)) && image.height.is_some_and(|h| h >= 32.0);
        let label = (!image.alt.is_empty()).then(|| SharedString::from(image.alt.clone()));
        if !big && label.is_none() {
            return div().into_any_element();
        }
        div()
            .max_w_full()
            .when_some(width.filter(|_| big), |d, w| d.w(px(w)))
            .when(big && full, |d| d.w_full())
            .when_some(image.height.filter(|_| big), |d, h| d.h(px(h.min(400.0))))
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .p(px(4.0))
            .rounded(px(4.0))
            .border_1()
            .border_color(rgba(self.ink.rule))
            .overflow_hidden()
            .text_size(px(12.0))
            .text_color(rgba(self.ink.faint))
            .when(big, |d| d.child(icon("image", self.ink.faint, 18.0)))
            .when_some(label, |d, label| {
                d.child(div().min_w_0().truncate().child(label))
            })
            .into_any_element()
    }
}

/// A cell with no width of its own: it takes a share of the row.
fn free_width(cell: &Block) -> bool {
    match cell {
        Block::Box(b) => b.style.width.is_none(),
        _ => true,
    }
}

fn align(d: gpui::Div, align: Align) -> gpui::Div {
    match align {
        Align::Start => d,
        Align::Center => d.text_center(),
        Align::End => d.text_right(),
    }
}

/// The format GPUI decodes a picture of `kind` as; `None` for SVG, which
/// mail never hands GPUI as it is: GPUI would load the files it links to.
/// It is drawn to a bitmap by `katna_preview::svg` instead.
pub(super) fn format(kind: ImageKind) -> Option<gpui::ImageFormat> {
    Some(match kind {
        ImageKind::Png => gpui::ImageFormat::Png,
        ImageKind::Jpeg => gpui::ImageFormat::Jpeg,
        ImageKind::Gif => gpui::ImageFormat::Gif,
        ImageKind::Webp => gpui::ImageFormat::Webp,
        ImageKind::Bmp => gpui::ImageFormat::Bmp,
        ImageKind::Ico => gpui::ImageFormat::Ico,
        ImageKind::Svg => return None,
    })
}

/// The kind of a picture GPUI decoded, for printing it.
pub(super) fn kind(format: gpui::ImageFormat) -> Option<ImageKind> {
    Some(match format {
        gpui::ImageFormat::Png => ImageKind::Png,
        gpui::ImageFormat::Jpeg => ImageKind::Jpeg,
        gpui::ImageFormat::Gif => ImageKind::Gif,
        gpui::ImageFormat::Webp => ImageKind::Webp,
        gpui::ImageFormat::Bmp => ImageKind::Bmp,
        gpui::ImageFormat::Ico => ImageKind::Ico,
        gpui::ImageFormat::Svg => ImageKind::Svg,
        gpui::ImageFormat::Tiff | gpui::ImageFormat::Pnm => return None,
    })
}

/// Calls `f` with every image of `blocks`, in order, until it says stop.
fn each_image(blocks: &[Block], f: &mut impl FnMut(&ImageSource) -> bool) -> bool {
    for block in blocks {
        let go_on = match block {
            Block::Box(b) => each_image(&b.children, f),
            Block::Text(t) => t.inlines.iter().all(|inline| match inline {
                Inline::Image(image) => f(&image.source),
                _ => true,
            }),
            Block::Rule => true,
        };
        if !go_on {
            return false;
        }
    }
    true
}

/// The remote image URLs of `doc`, each once, at most
/// [`MAX_REMOTE_IMAGES`]: the rest stay hidden.
pub(super) fn remote_urls(doc: &Document) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    each_image(&doc.blocks, &mut |source| {
        if let ImageSource::Remote(url) = source
            && !out.contains(url)
        {
            out.push(url.clone());
        }
        out.len() < MAX_REMOTE_IMAGES
    });
    out
}

/// The links of `doc` (of text and of pictures), in order, at most
/// [`MAX_LINKS`]: where its call links are looked for.
pub(super) fn links(doc: &Document) -> Vec<&str> {
    fn walk<'a>(blocks: &'a [Block], out: &mut Vec<&'a str>) {
        for block in blocks {
            if out.len() >= MAX_LINKS {
                return;
            }
            match block {
                Block::Box(b) => walk(&b.children, out),
                Block::Text(t) => out.extend(t.inlines.iter().filter_map(|inline| match inline {
                    Inline::Text(run) => run.style.link.as_deref(),
                    Inline::Image(image) => image.link.as_deref(),
                })),
                Block::Rule => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(&doc.blocks, &mut out);
    out.dedup();
    out.truncate(MAX_LINKS);
    out
}

/// At most this many links of a mail are looked at for call links.
const MAX_LINKS: usize = 500;

/// The SVG pictures `doc` carries, each once, at most [`MAX_DRAWN_SVGS`].
pub(super) fn carried_svgs(doc: &Document) -> Vec<Arc<[u8]>> {
    let mut out: Vec<Arc<[u8]>> = Vec::new();
    each_image(&doc.blocks, &mut |source| {
        if let ImageSource::Data {
            kind: ImageKind::Svg,
            bytes,
        } = source
            && !out.iter().any(|b| Arc::ptr_eq(b, bytes))
        {
            out.push(bytes.clone());
        }
        out.len() < MAX_DRAWN_SVGS
    });
    out
}

/// `styled` in `holder` with `links` (byte ranges and the address each
/// opens) clickable, opening in the browser as the reading pane does,
/// and telling `hover` which one is under the pointer. `id` tells the
/// links of one message apart.
pub(super) fn linked_text(
    holder: Div,
    styled: StyledText,
    links: Vec<(Range<usize>, String)>,
    id: usize,
    hover: Option<Links>,
) -> AnyElement {
    let (ranges, urls): (Vec<_>, Vec<_>) = links.into_iter().unzip();
    let urls = Arc::new(urls);
    let clicked = urls.clone();
    let opener = hover.clone();
    let mut body = InteractiveText::new(("rich-text", id), styled).on_click(
        ranges.clone(),
        move |ix, window, cx: &mut App| {
            if let Some(url) = clicked.get(ix) {
                match &opener {
                    Some(links) => links.open(url, window.mouse_position(), cx),
                    None => cx.open_url(url),
                }
            }
        },
    );
    let Some(hover) = hover else {
        return holder.child(body).into_any_element();
    };
    let leave = hover.clone();
    body = body.on_hover(move |ix, _, _, cx| {
        let url = ix
            .and_then(|ix| ranges.iter().position(|r| r.contains(&ix)))
            .and_then(|link| urls.get(link))
            .cloned();
        hover.hover(id, url, cx);
    });
    // The text's own hover ends only when the pointer moves on it.
    holder
        .id(("rich-links", id))
        .on_hover(move |hovered, _, cx| {
            if !*hovered {
                leave.hover(id, None, cx);
            }
        })
        .child(body)
        .into_any_element()
}

/// `text` as the next of `pieces`, in a holder `style` shapes, with its
/// links (see [`find_links`]) in the link colour and opening on a click.
pub(super) fn linked_piece(
    pieces: &mut Pieces,
    text: SharedString,
    anchors: &[(String, String)],
    style: impl FnOnce(Div) -> Div,
    id: usize,
    hover: Option<Links>,
    th: &Theme,
) -> AnyElement {
    let links = find_links(&text, anchors);
    let color = HighlightStyle {
        color: Some(rgba(th.accent).into()),
        ..Default::default()
    };
    let highlights = links.iter().map(|(r, _)| (r.clone(), color)).collect();
    let (styled, holder) = pieces.piece(text, highlights);
    let holder = style(holder);
    if links.is_empty() {
        return holder.child(styled).into_any_element();
    }
    linked_text(holder, styled, links, id, hover)
}

/// The text links of `doc` in order: the words that are linked, with
/// spaces as text has them, and the address they open. Only addresses a
/// browser or mail app opens are kept.
pub(super) fn anchors(doc: &Document) -> Vec<(String, String)> {
    fn walk(blocks: &[Block], out: &mut Vec<(String, String)>) {
        for block in blocks {
            match block {
                Block::Box(b) => walk(&b.children, out),
                Block::Text(t) => {
                    let mut last: Option<(String, &str)> = None;
                    for inline in &t.inlines {
                        let run = match inline {
                            Inline::Text(run) => Some(run),
                            Inline::Image(_) => None,
                        };
                        match (
                            run.and_then(|r| Some((r, r.style.link.as_deref()?))),
                            &mut last,
                        ) {
                            (Some((run, url)), Some((words, at))) if *at == url => {
                                words.push_str(&run.text);
                            }
                            (next, _) => {
                                out.extend(last.take().map(|(w, u)| (w, u.to_owned())));
                                last = next.map(|(run, url)| (run.text.clone(), url));
                            }
                        }
                    }
                    out.extend(last.map(|(w, u)| (w, u.to_owned())));
                }
                Block::Rule => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(&doc.blocks, &mut out);
    out.retain_mut(|(words, url)| {
        *words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        let scheme = url.split_once(':').map(|(s, _)| s.to_ascii_lowercase());
        words.chars().count() > 1
            && matches!(scheme.as_deref(), Some("http" | "https" | "mailto" | "tel"))
    });
    out
}

/// Where `text` links to: the web and mail addresses written out in it,
/// and the words of `anchors` (a mail's own links, from [`anchors`])
/// found in it in their order. Byte ranges, in order, with the address
/// each opens.
pub(super) fn find_links(text: &str, anchors: &[(String, String)]) -> Vec<(Range<usize>, String)> {
    let mut found: Vec<(Range<usize>, String)> = Vec::new();
    let mut from = 0;
    while let Some((start, end)) = katna_ui::rich::html::find_url(&text[from..]) {
        let (start, end) = (from + start, from + end);
        let url = &text[start..end];
        let url = if url.starts_with("www.") {
            format!("http://{url}")
        } else {
            url.to_owned()
        };
        found.push((start..end, url));
        from = end;
    }
    for at in mail_addresses(text) {
        if !found
            .iter()
            .any(|(r, _)| r.start < at.end && at.start < r.end)
        {
            found.push((at.clone(), format!("mailto:{}", &text[at])));
        }
    }
    let mut after = 0;
    for (words, url) in anchors {
        let Some(start) = text[after..].find(words.as_str()).map(|at| after + at) else {
            continue;
        };
        let range = start..start + words.len();
        after = range.end;
        if !found
            .iter()
            .any(|(r, _)| r.start < range.end && range.start < r.end)
        {
            found.push((range, url.clone()));
        }
    }
    found.sort_by_key(|(r, _)| r.start);
    found
}

/// The mail addresses written out in `text`, as byte ranges.
fn mail_addresses(text: &str) -> Vec<Range<usize>> {
    let local = |c: char| c.is_alphanumeric() || "._%+-".contains(c);
    let domain = |c: char| c.is_alphanumeric() || ".-".contains(c);
    let mut out = Vec::new();
    for (at, _) in text.match_indices('@') {
        let start = text[..at]
            .char_indices()
            .rev()
            .take_while(|(_, c)| local(*c))
            .last()
            .map_or(at, |(i, _)| i);
        let end = text[at + 1..]
            .char_indices()
            .take_while(|(_, c)| domain(*c))
            .last()
            .map_or(at + 1, |(i, c)| at + 1 + i + c.len_utf8());
        let host = text[at + 1..end].trim_end_matches(['.', '-']);
        let end = at + 1 + host.len();
        let name = text[start..at].trim_start_matches('.');
        let start = at - name.len();
        if !name.is_empty()
            && host.contains('.')
            && !host.starts_with('.')
            && out.last().is_none_or(|r: &Range<usize>| r.end <= start)
        {
            out.push(start..end);
        }
    }
    out
}

/// A link's address as the foot of the reading pane shows it: what comes
/// before the host, the host (IDN as punycode; a very long one keeps its
/// end, where the name that owns it is), and the rest. A name and
/// password before the host (`https://bank.example@evil.example/`) are
/// left out: they only disguise it.
pub(super) fn link_parts(link: &str) -> (String, String, String) {
    let Ok(url) = url::Url::parse(link) else {
        return (String::new(), String::new(), link.to_owned());
    };
    let Some(host) = url.host_str() else {
        // mailto: and such: no host to single out.
        let (scheme, rest) = link.split_once(':').unwrap_or(("", link));
        return (format!("{scheme}:"), rest.to_owned(), String::new());
    };
    const MAX_HOST: usize = 64;
    let mut host = host.to_owned();
    if host.len() > MAX_HOST {
        let cut = host.len() - MAX_HOST;
        host = format!("…{}", &host[cut..]);
    }
    if let Some(port) = url.port() {
        host.push_str(&format!(":{port}"));
    }
    let mut rest = url.path().to_owned();
    if rest == "/" && url.query().is_none() && url.fragment().is_none() {
        rest.clear();
    }
    if let Some(query) = url.query() {
        rest.push('?');
        rest.push_str(query);
    }
    if let Some(fragment) = url.fragment() {
        rest.push('#');
        rest.push_str(fragment);
    }
    (format!("{}://", url.scheme()), host, rest)
}

/// The address of the link under the pointer, at the foot of the reading
/// pane: quiet, with its host standing out.
pub(super) fn link_status(link: &str, th: &Theme) -> AnyElement {
    let (before, host, rest) = link_parts(link);
    div()
        .absolute()
        .left(px(8.0))
        .bottom(px(8.0))
        .max_w(relative(0.8))
        .flex()
        .flex_row()
        .items_center()
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(6.0))
        .bg(rgba(th.read_row))
        .border_1()
        .border_color(rgba(th.outline))
        .shadow_sm()
        .text_size(px(12.0))
        .line_height(px(18.0))
        .text_color(rgba(th.text_faint))
        .whitespace_nowrap()
        .overflow_hidden()
        .child(div().flex_none().child(before))
        .child(
            div()
                .flex_none()
                .text_color(rgba(th.text))
                .font_weight(FontWeight::MEDIUM)
                .child(host),
        )
        .child(div().min_w_0().truncate().child(rest))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_parts_single_out_the_real_host() {
        let parts = |link: &str| {
            let (a, b, c) = link_parts(link);
            (a.as_str().to_owned(), b, c)
        };
        assert_eq!(
            parts("https://paypa1-secure.example/login?next=1#top"),
            (
                "https://".to_owned(),
                "paypa1-secure.example".to_owned(),
                "/login?next=1#top".to_owned()
            )
        );
        assert_eq!(
            parts("https://www.paypal.com@evil.example/account"),
            (
                "https://".to_owned(),
                "evil.example".to_owned(),
                "/account".to_owned()
            )
        );
        // Cyrillic "а" in "pаypal": shown as the punycode it really is.
        assert_eq!(parts("https://p\u{430}ypal.com/").1, "xn--pypal-4ve.com");
        assert_eq!(
            parts("http://Example.ORG:8080"),
            (
                "http://".to_owned(),
                "example.org:8080".to_owned(),
                String::new()
            )
        );
        assert_eq!(
            parts("mailto:ada@example.org"),
            (
                "mailto:".to_owned(),
                "ada@example.org".to_owned(),
                String::new()
            )
        );
        let long = format!("https://{}.evil.example/", "a.".repeat(60));
        let host = parts(&long).1;
        assert!(host.starts_with('…') && host.ends_with(".evil.example"));
    }

    #[test]
    fn remote_images_are_capped() {
        let html: String = (0..MAX_REMOTE_IMAGES + 50)
            .map(|i| format!(r#"<img src="https://img.example/{i}.png" width="40" height="40">"#))
            .chain(std::iter::once(
                r#"<img src="https://img.example/0.png" width="40" height="40">"#.to_owned(),
            ))
            .collect();
        let doc = katna_render::html::document(&html, &|_| None);
        let urls = remote_urls(&doc);
        assert_eq!(urls.len(), MAX_REMOTE_IMAGES);
        assert_eq!(urls[0], "https://img.example/0.png");
    }

    #[test]
    fn links_are_found_in_text() {
        let text = "See www.example.com/a, mail sara@example.org. Or our site.";
        let anchors = vec![("our site".to_owned(), "https://example.net/".to_owned())];
        let found = find_links(text, &anchors);
        let shown: Vec<(&str, &str)> = found
            .iter()
            .map(|(r, u)| (&text[r.clone()], u.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("www.example.com/a", "http://www.example.com/a"),
                ("sara@example.org", "mailto:sara@example.org"),
                ("our site", "https://example.net/"),
            ]
        );
    }

    #[test]
    fn addresses_need_a_host() {
        assert!(find_links("me@home and @here", &[]).is_empty());
    }
}
