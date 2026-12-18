//! Message bodies, from the backend's sanitized trees to GPUI elements.
//!
//! The sanitizer runs in Rust (`core/src/message/html`): `reader.open`
//! returns `nativeRender.document`, a tree of `root` / `element` / `text`
//! nodes with everything dangerous removed. This is the GPUI port of the
//! client half of the renderer (once TypeScript in omamail): it
//! flattens layout tables into blocks, keeps data tables and picture rows,
//! paints the sender's boxes, and checks every value again on the way out.
//!
//! What leaves the tree is structural, never markup: text (with its entity
//! references decoded here), links that are `mailto:` or http(s) to a public
//! host, and images whose bytes are already in the message (`data:` raster).
//! A remote source is never fetched from here.

use std::{rc::Rc, sync::Arc};

use base64::Engine;
use gpui_kit::{
    AnyElement, App, FontStyle, FontWeight, HighlightStyle, Hsla, Image, ImageFormat,
    InteractiveText, IntoElement, ParentElement, Rgba, SharedString, StrikethroughStyle,
    StyledText, Styled, TextAlign, UnderlineStyle, Window, div, img, prelude::FluentBuilder, px,
};
use noir_ui::{MONO_FAMILIES, Theme};
use serde_json::Value;

const MAX_DEPTH: usize = 160;

pub type LinkHandler = Rc<dyn Fn(&str, &mut Window, &mut App)>;

// ------------------------------------------------------------------ blocks

#[derive(Clone, Default, PartialEq)]
struct Inline {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    mono: bool,
    color: Option<Hsla>,
    /// The sender's font size in px, when it says one.
    size: Option<f32>,
    link: Option<SharedString>,
    /// The link's own colour and underline, when its element sets them
    /// (`<a style="color:..;text-decoration:none">`); else Mail's blue.
    link_color: Option<Hsla>,
    no_underline: bool,
}

#[derive(Clone)]
struct Span {
    text: String,
    style: Inline,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Align {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Clone)]
enum Block {
    Paragraph { spans: Vec<Span>, heading: u8 },
    Quote(Vec<Block>),
    List { ordered: bool, start: u32, items: Vec<Vec<Block>> },
    Pre(String),
    Rule,
    /// Drawn at the sender's width (never wider than the column), at the
    /// picture's own aspect ratio.
    Image { image: Arc<Image>, width: Option<f32> },
    Boxed(BoxStyle, Vec<Block>),
    Row(Vec<Vec<Block>>),
    Table(Vec<Vec<Vec<Block>>>),
}

#[derive(Clone, Default)]
struct BoxStyle {
    bg: Option<Hsla>,
    fg: Option<Hsla>,
    /// How the text inside lines up.
    align: Align,
    /// Where a box narrower than its column sits in it (the parent's
    /// alignment: `<table align=center>` centres the table, not its text).
    place: Align,
    padding: [f32; 4],
    radius: f32,
    width: Option<f32>,
    /// A hairline in the sender's colour on the sides it names
    /// (top, right, bottom, left).
    border: Option<(Hsla, [bool; 4])>,
}

impl BoxStyle {
    /// A painted box around one short line is a button: it keeps its own
    /// width instead of filling the column.
    fn is_button(&self, inner: &[Block]) -> bool {
        self.bg.is_some()
            && matches!(inner, [Block::Paragraph { spans, .. }]
                if spans.iter().map(|s| s.text.chars().count()).sum::<usize>() <= 48
                    && !spans.iter().any(|s| s.text.contains('\n')))
    }
}

/// A body ready to draw: built once per message, drawn every frame.
#[derive(Clone)]
pub struct Body {
    blocks: Vec<Block>,
}

impl Body {
    /// The sender's sanitized document (`nativeRender.document`).
    pub fn from_tree(tree: &Value) -> Self {
        let mut builder = Builder::default();
        builder.node(tree, 0);
        Self {
            blocks: builder.finish(),
        }
    }

    /// A plain-text body: paragraphs, `>` quotes as Mail's quote bars, bare
    /// web addresses as links.
    pub fn from_plain(text: &str) -> Self {
        Self {
            blocks: plain_blocks(&readable_text(text)),
        }
    }

    /// Text made from a message's HTML: a line that is only a picture
    /// marker (`[image 3]`) becomes that picture when its bytes are here
    /// (`data:` raster) and is dropped otherwise.
    pub fn from_plain_with_images(text: &str, images: &[String]) -> Self {
        let mut blocks = Vec::new();
        let mut run = String::new();
        let flush = |run: &mut String, blocks: &mut Vec<Block>| {
            if !run.trim().is_empty() {
                blocks.extend(plain_blocks(&readable_text(run)));
            }
            run.clear();
        };
        for line in text.lines() {
            let marker = line
                .trim()
                .strip_prefix("[image ")
                .and_then(|rest| rest.strip_suffix(']'))
                .and_then(|n| n.trim().parse::<usize>().ok());
            match marker {
                Some(n) => {
                    if let Some(image) = images.get(n.wrapping_sub(1)).and_then(|s| decode_data_image(s)) {
                        flush(&mut run, &mut blocks);
                        blocks.push(Block::Image { image, width: None });
                    }
                }
                None => {
                    run.push_str(line);
                    run.push('\n');
                }
            }
        }
        flush(&mut run, &mut blocks);
        Self { blocks }
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// Draws the body with its text at `zoom` (1 = the sender's sizes).
    pub fn render(&self, on_link: LinkHandler, zoom: f32, cx: &App) -> AnyElement {
        let theme = Theme::get(cx).clone();
        let mut counter = Draw { n: 0, zoom };
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .text_size(px(14. * zoom))
            .line_height(px(20. * zoom))
            .text_color(theme.label)
            .children(
                self.blocks
                    .iter()
                    .map(|b| render_block(b, &theme, theme.content, &on_link, &mut counter)),
            )
            .into_any_element()
    }
}

// ----------------------------------------------------------------- builder

#[derive(Default)]
struct Builder {
    /// Finished blocks of the innermost open container.
    stack: Vec<Vec<Block>>,
    spans: Vec<Span>,
    inline: Vec<Inline>,
    heading: u8,
    in_link: usize,
    in_cell: usize,
    box_align: Vec<Align>,
}

fn name_of(node: &Value) -> String {
    if node["type"] == "element" {
        node["name"].as_str().unwrap_or("").to_ascii_lowercase()
    } else {
        String::new()
    }
}

fn children(node: &Value) -> &[Value] {
    node["children"].as_array().map(Vec::as_slice).unwrap_or(&[])
}

fn attr<'a>(node: &'a Value, name: &str) -> &'a str {
    node["attrs"]
        .as_array()
        .and_then(|attrs| {
            attrs
                .iter()
                .find(|a| a["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name)))
        })
        .and_then(|a| a["value"].as_str())
        .unwrap_or("")
}

const DROPPED: &[&str] = &[
    "head", "style", "script", "title", "meta", "link", "template", "noscript", "iframe",
    "object", "embed", "svg", "math", "form", "input", "button", "select", "textarea", "video",
    "audio", "canvas",
];
const BLOCKS: &[&str] = &[
    "p", "div", "section", "article", "header", "footer", "main", "aside", "address", "center",
    "body", "html", "dl", "dt", "dd", "figure", "figcaption", "nav", "td", "th", "tr", "tbody",
    "thead", "tfoot", "caption", "details", "summary", "fieldset", "legend",
];
const BOX_ELEMENTS: &[&str] = &[
    "body", "div", "p", "center", "table", "td", "th", "section", "article", "header", "footer",
    "main", "aside", "address",
];
const LAYOUT_CONTENT: &[&str] = &[
    "table", "p", "div", "ul", "ol", "dl", "blockquote", "pre", "img", "h1", "h2", "h3", "h4",
    "h5", "h6", "section", "article", "center",
];

impl Builder {
    fn current(&self) -> Inline {
        self.inline.last().cloned().unwrap_or_default()
    }

    fn push_text(&mut self, text: &str) {
        let style = self.current();
        let text = collapse_whitespace(text);
        if text.is_empty() {
            return;
        }
        // Collapse whitespace across span boundaries, as a browser does.
        let starts_blank = text.starts_with(' ');
        let prev_blank = self
            .spans
            .last()
            .map(|s| s.text.ends_with(' ') || s.text.ends_with('\n'))
            .unwrap_or(true);
        let text = if starts_blank && prev_blank {
            text.trim_start().to_owned()
        } else {
            text
        };
        if text.is_empty() {
            return;
        }
        if self.in_link == 0 {
            // Bare web addresses in prose become links.
            for (piece, link) in split_bare_links(&text) {
                let mut style = style.clone();
                if let Some(link) = link {
                    style.link = Some(link.into());
                }
                self.append_span(piece, style);
            }
        } else {
            self.append_span(text, style);
        }
    }

    fn append_span(&mut self, text: String, style: Inline) {
        if let Some(last) = self.spans.last_mut()
            && last.style == style
        {
            last.text.push_str(&text);
            return;
        }
        self.spans.push(Span { text, style });
    }

    fn line_break(&mut self) {
        let style = self.current();
        if let Some(last) = self.spans.last_mut() {
            while last.text.ends_with(' ') {
                last.text.pop();
            }
        }
        self.append_span("\n".into(), style);
    }

    fn flush(&mut self) {
        let mut spans = std::mem::take(&mut self.spans);
        // Trim the paragraph's edges.
        while spans.first().is_some_and(|s| s.text.trim().is_empty()) {
            spans.remove(0);
        }
        while spans.last().is_some_and(|s| s.text.trim().is_empty()) {
            spans.pop();
        }
        if let Some(first) = spans.first_mut() {
            first.text = first.text.trim_start().to_owned();
        }
        if let Some(last) = spans.last_mut() {
            last.text = last.text.trim_end().to_owned();
        }
        if !spans.is_empty() {
            let heading = self.heading;
            self.emit(Block::Paragraph { spans, heading });
        }
    }

    fn emit(&mut self, block: Block) {
        if self.stack.is_empty() {
            self.stack.push(Vec::new());
        }
        self.stack.last_mut().unwrap().push(block);
    }

    fn open(&mut self) {
        self.flush();
        self.stack.push(Vec::new());
    }

    fn close(&mut self) -> Vec<Block> {
        self.flush();
        self.stack.pop().unwrap_or_default()
    }

    fn finish(mut self) -> Vec<Block> {
        self.flush();
        let mut all = Vec::new();
        for level in self.stack.drain(..) {
            all.extend(level);
        }
        all
    }

    fn with_inline(&mut self, change: impl FnOnce(&mut Inline), body: impl FnOnce(&mut Self)) {
        let mut style = self.current();
        change(&mut style);
        self.inline.push(style);
        body(self);
        self.inline.pop();
    }

    fn children(&mut self, node: &Value, depth: usize) {
        for child in children(node) {
            self.node(child, depth + 1);
        }
    }

    fn node(&mut self, node: &Value, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        match node["type"].as_str() {
            Some("text") => {
                if node["raw"] != true {
                    let text = decode_references(node["text"].as_str().unwrap_or(""));
                    self.push_text(&text);
                }
                return;
            }
            Some("root") => {
                self.children(node, depth);
                return;
            }
            Some("element") => {}
            _ => return,
        }
        let name = name_of(node);
        if DROPPED.contains(&name.as_str()) {
            return;
        }
        // Text styles the sender set on any element pass to the text inside.
        let color = css_color(&style_value(node, "color"))
            .or_else(|| (name == "font").then(|| css_color(attr(node, "color"))).flatten());
        let size = font_size(&style_value(node, "font-size")).or_else(|| {
            (name == "font").then(|| font_tag_size(attr(node, "size"))).flatten()
        });
        let weight = style_value(node, "font-weight");
        let bold = matches!(weight.trim(), "bold" | "bolder" | "600" | "700" | "800" | "900");
        let italic = style_value(node, "font-style").trim() == "italic";
        if color.is_some() || size.is_some() || bold || italic {
            self.with_inline(
                |s| {
                    if color.is_some() {
                        s.color = color;
                    }
                    if size.is_some() {
                        s.size = size;
                    }
                    s.bold |= bold;
                    s.italic |= italic;
                },
                |b| b.element(node, &name, depth),
            );
        } else {
            self.element(node, &name, depth);
        }
    }

    fn element(&mut self, node: &Value, name: &str, depth: usize) {
        match name {
            "br" => self.line_break(),
            "hr" => {
                self.flush();
                self.emit(Block::Rule);
            }
            "b" | "strong" => self.with_inline(|s| s.bold = true, |b| b.children(node, depth)),
            "i" | "em" | "cite" | "var" | "dfn" => {
                self.with_inline(|s| s.italic = true, |b| b.children(node, depth))
            }
            "u" | "ins" => self.with_inline(|s| s.underline = true, |b| b.children(node, depth)),
            "s" | "strike" | "del" => {
                self.with_inline(|s| s.strike = true, |b| b.children(node, depth))
            }
            "code" | "tt" | "kbd" | "samp" => {
                self.with_inline(|s| s.mono = true, |b| b.children(node, depth))
            }
            "font" | "span" => self.children(node, depth),
            "a" if background_of(node).is_some() && self.in_link == 0 => {
                let bg = background_of(node).unwrap();
                let fg = readable_on(bg, css_color(&style_value(node, "color")));
                let mut padding = padding_of(node);
                if padding.iter().all(|p| *p == 0.) {
                    padding = [8., 16., 8., 16.];
                }
                let style = BoxStyle {
                    bg: Some(bg),
                    fg: Some(fg),
                    align: Align::Center,
                    place: *self.box_align.last().unwrap_or(&Align::Start),
                    padding,
                    radius: pixels(&style_value(node, "border-radius"), 24.),
                    width: None,
                    border: border_of(node),
                };
                self.open();
                let target = link_target(attr(node, "href"));
                if target.is_empty() {
                    self.children(node, depth);
                } else {
                    // A button's label is drawn in the button's colour.
                    self.in_link += 1;
                    self.with_inline(
                        |s| {
                            s.link = Some(target.into());
                            s.link_color = Some(fg);
                            s.no_underline = true;
                            s.color = Some(fg);
                        },
                        |b| b.children(node, depth),
                    );
                    self.in_link -= 1;
                }
                let inner = self.close();
                if !inner.is_empty() {
                    self.emit(Block::Boxed(style, inner));
                }
            }
            "a" => {
                let target = link_target(attr(node, "href"));
                if target.is_empty() || self.in_link > 0 {
                    self.children(node, depth);
                } else {
                    let own = css_color(&style_value(node, "color"));
                    let plain = style_value(node, "text-decoration").trim().starts_with("none");
                    self.in_link += 1;
                    self.with_inline(
                        |s| {
                            s.link = Some(target.into());
                            s.link_color = own;
                            s.no_underline = plain;
                        },
                        |b| b.children(node, depth),
                    );
                    self.in_link -= 1;
                }
            }
            "img" => self.image(node),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = name.as_bytes()[1] - b'0';
                self.flush();
                let outer = self.heading;
                self.heading = if self.in_cell > 0 { 6 } else { level };
                self.children(node, depth);
                self.flush();
                self.heading = outer;
            }
            "blockquote" => {
                self.open();
                self.children(node, depth);
                let inner = self.close();
                if !inner.is_empty() {
                    self.emit(Block::Quote(inner));
                }
            }
            "pre" => {
                self.flush();
                let text = decode_references(&text_of(node, 0));
                let text = text.trim_end_matches('\n').to_owned();
                if !text.trim().is_empty() {
                    self.emit(Block::Pre(text));
                }
            }
            "ul" | "ol" => {
                self.flush();
                let ordered = name == "ol";
                let start = attr(node, "start").trim().parse::<u32>().unwrap_or(1).min(99_999);
                let mut items = Vec::new();
                for child in children(node) {
                    if name_of(child) == "li" {
                        self.open();
                        self.children(child, depth + 1);
                        let item = self.close();
                        if !item.is_empty() {
                            items.push(item);
                        }
                    } else {
                        self.node(child, depth + 1);
                    }
                }
                if !items.is_empty() {
                    self.emit(Block::List { ordered, start, items });
                }
            }
            "li" => {
                self.flush();
                self.children(node, depth);
                self.flush();
            }
            "table" => {
                if is_data_table(node) {
                    self.data_table(node, depth);
                } else {
                    self.layout_table(node, depth);
                }
            }
            _ if BOX_ELEMENTS.contains(&name) || BLOCKS.contains(&name) => {
                self.in_box(node, |b| b.children(node, depth));
            }
            // Unknown inline elements keep their text.
            _ => self.children(node, depth),
        }
    }

    fn image(&mut self, node: &Value) {
        let src = attr(node, "src");
        let tracking = attr(node, "width").trim() == "1" || attr(node, "height").trim() == "1";
        match decode_data_image(src) {
            Some(image) if !tracking => {
                self.flush();
                let width = attr(node, "width")
                    .trim()
                    .trim_end_matches("px")
                    .parse::<f32>()
                    .ok()
                    .or_else(|| font_free_pixels(&style_value(node, "width")))
                    .filter(|w| *w > 1.);
                self.emit(Block::Image {
                    image,
                    width: width.map(|w| w.min(4096.)),
                });
            }
            _ => {
                let alt = decode_references(attr(node, "alt"));
                let alt = alt.trim();
                if !alt.is_empty() && !tracking {
                    self.push_text(alt);
                }
            }
        }
    }

    /// A sender's box: background, alignment, padding, radius.
    fn in_box(&mut self, node: &Value, body: impl FnOnce(&mut Self)) {
        let name = name_of(node);
        if !BOX_ELEMENTS.contains(&name.as_str()) || self.in_cell > 0 || self.in_link > 0 {
            self.flush();
            body(self);
            self.flush();
            return;
        }
        let bg = background_of(node);
        let inherited = *self.box_align.last().unwrap_or(&Align::Start);
        // Tables do not pass their surroundings' text alignment in (quirks
        // mode, which is how mail is drawn); the sanitizer marks them. A
        // table's own `align` places the table; only CSS aligns its text.
        let table = has_attr(node, "data-table") || name == "table";
        let (own_align, parent) = if table {
            let text = style_value(node, "text-align");
            let place = match attr(node, "align").trim().to_ascii_lowercase().as_str() {
                "center" | "middle" => Align::Center,
                "right" => Align::End,
                "left" => Align::Start,
                _ => inherited,
            };
            ((!text.is_empty()).then(|| align_of(node)).flatten(), place)
        } else {
            (align_of(node), inherited)
        };
        let border = border_of(node);
        let padding = padding_of(node);
        let max_width = font_free_pixels(&style_value(node, "max-width"))
            .or_else(|| font_free_pixels(&style_value(node, "width")))
            .or_else(|| attr(node, "width").trim().parse::<f32>().ok())
            .filter(|w| *w >= 40.);
        let padded = padding.iter().any(|p| *p > 0.);
        if bg.is_none() && own_align.is_none() && border.is_none() && max_width.is_none() && !padded && !table {
            self.flush();
            body(self);
            self.flush();
            return;
        }
        let fg = bg.map(|bg| {
            readable_on(
                bg,
                css_color(&style_value(node, "color")).or_else(|| css_color(attr(node, "color"))),
            )
        });
        let style = BoxStyle {
            bg,
            fg,
            align: own_align.unwrap_or(if table { Align::Start } else { parent }),
            place: parent,
            padding,
            radius: if bg.is_some() || border.is_some() {
                pixels(&style_value(node, "border-radius"), 24.)
            } else {
                0.
            },
            width: max_width.map(|w| w.min(4096.)),
            border,
        };
        self.box_align.push(style.align);
        self.open();
        body(self);
        let inner = self.close();
        self.box_align.pop();
        if !inner.is_empty() {
            self.emit(Block::Boxed(style, inner));
        }
    }

    fn cell_blocks(&mut self, cell: &Value, depth: usize) -> Vec<Block> {
        self.open();
        self.in_box(cell, |b| b.children(cell, depth + 2));
        self.close()
    }

    fn layout_table(&mut self, table: &Value, depth: usize) {
        self.in_box(table, |b| {
            for row in own_rows(table) {
                let cells = cells_of(row);
                if is_picture_row(&cells) {
                    b.flush();
                    b.in_cell += 1;
                    let columns: Vec<Vec<Block>> =
                        cells.iter().map(|cell| b.cell_blocks(cell, depth)).collect();
                    b.in_cell -= 1;
                    b.emit(Block::Row(columns));
                    continue;
                }
                for cell in cells {
                    if is_empty_cell(cell) {
                        continue;
                    }
                    b.flush();
                    b.in_box(cell, |b| b.children(cell, depth + 2));
                    b.flush();
                }
            }
        });
    }

    fn data_table(&mut self, table: &Value, depth: usize) {
        self.flush();
        let mut rows = Vec::new();
        self.in_cell += 1;
        for row in own_rows(table) {
            let cells: Vec<Vec<Block>> = cells_of(row)
                .iter()
                .map(|cell| {
                    self.open();
                    let bold = name_of(cell) == "th";
                    self.with_inline(|s| s.bold |= bold, |b| b.children(cell, depth + 2));
                    self.close()
                })
                .collect();
            rows.push(cells);
        }
        self.in_cell -= 1;
        if !rows.is_empty() {
            self.emit(Block::Table(rows));
        }
    }
}

/// A CSS font size in px: px, pt, em/rem (of 14 px), %, or a keyword.
fn font_size(value: &str) -> Option<f32> {
    let v = value.trim().trim_end_matches("!important").trim().to_ascii_lowercase();
    if v.is_empty() {
        return None;
    }
    let number = |suffix: &str| v.strip_suffix(suffix).and_then(|n| n.trim().parse::<f32>().ok());
    let px = if let Some(n) = number("px") {
        n
    } else if let Some(n) = number("pt") {
        n * 4. / 3.
    } else if let Some(n) = number("rem").or_else(|| number("em")) {
        n * 14.
    } else if let Some(n) = number("%") {
        n * 14. / 100.
    } else {
        match v.as_str() {
            "xx-small" => 9.,
            "x-small" => 10.,
            "small" => 13.,
            "medium" => 14.,
            "large" => 18.,
            "x-large" => 24.,
            "xx-large" => 32.,
            _ => v.parse::<f32>().ok()?,
        }
    };
    // Below 9 px is hidden text in all but name; above 40 a banner.
    (px.is_finite() && px > 0.).then(|| px.clamp(9., 40.))
}

/// `<font size=1..7>`.
fn font_tag_size(value: &str) -> Option<f32> {
    let n: i32 = value.trim().trim_start_matches('+').parse().ok()?;
    Some([10., 13., 14., 18., 24., 32., 40.][(n.clamp(1, 7) - 1) as usize])
}

fn own_rows(table: &Value) -> Vec<&Value> {
    let mut rows = Vec::new();
    for child in children(table) {
        match name_of(child).as_str() {
            "tr" => rows.push(child),
            "thead" | "tbody" | "tfoot" => {
                rows.extend(children(child).iter().filter(|r| name_of(r) == "tr"))
            }
            _ => {}
        }
    }
    rows
}

fn cells_of(row: &Value) -> Vec<&Value> {
    children(row)
        .iter()
        .filter(|c| matches!(name_of(c).as_str(), "td" | "th"))
        .collect()
}

fn holds_layout(node: &Value, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return true;
    }
    children(node)
        .iter()
        .any(|c| LAYOUT_CONTENT.contains(&name_of(c).as_str()) || holds_layout(c, depth + 1))
}

fn text_of(node: &Value, depth: usize) -> String {
    if depth > MAX_DEPTH {
        return String::new();
    }
    if node["type"] == "text" {
        return if node["raw"] == true {
            String::new()
        } else {
            node["text"].as_str().unwrap_or("").to_owned()
        };
    }
    if name_of(node) == "br" {
        return "\n".into();
    }
    children(node).iter().map(|c| text_of(c, depth + 1)).collect()
}

fn is_data_table(table: &Value) -> bool {
    let role = attr(table, "role").to_ascii_lowercase();
    if role == "presentation" || role == "none" {
        return false;
    }
    if children(table)
        .iter()
        .any(|c| matches!(name_of(c).as_str(), "caption" | "thead"))
    {
        return true;
    }
    let rows = own_rows(table);
    let cells: Vec<Vec<&Value>> = rows.iter().map(|r| cells_of(r)).collect();
    if cells.iter().any(|row| row.iter().any(|c| name_of(c) == "th")) {
        return true;
    }
    if rows.len() < 2 || cells.iter().any(|row| row.len() < 2) {
        return false;
    }
    let all: Vec<&&Value> = cells.iter().flatten().collect();
    if all.iter().any(|c| holds_layout(c, 0)) {
        return false;
    }
    let numeric = all
        .iter()
        .filter(|c| {
            let text = decode_references(&text_of(c, 0));
            let text = text.trim();
            !text.is_empty()
                && text.chars().any(|ch| ch.is_ascii_digit())
                && text
                    .chars()
                    .all(|ch| ch.is_ascii_digit() || " $€£¥%+-−.,:()/₺".contains(ch))
        })
        .count();
    numeric * 2 >= all.len()
}

fn images_in(node: &Value, depth: usize) -> usize {
    if depth > MAX_DEPTH {
        return 0;
    }
    if name_of(node) == "img" {
        return 1;
    }
    children(node).iter().map(|c| images_in(c, depth + 1)).sum()
}

fn holds_only(node: &Value, allowed: &[&str], depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return false;
    }
    children(node).iter().all(|c| {
        c["type"] != "element"
            || (allowed.contains(&name_of(c).as_str()) && holds_only(c, allowed, depth + 1))
    })
}

const PICTURE_CONTENT: &[&str] = &[
    "img", "a", "br", "span", "b", "strong", "i", "em", "small", "font", "p", "div",
];
const STORY_CONTENT: &[&str] = &[
    "img", "a", "br", "span", "b", "strong", "i", "em", "small", "font", "p", "div", "h1", "h2",
    "h3", "h4", "h5", "h6",
];

fn is_picture_cell(cell: &Value) -> bool {
    images_in(cell, 0) > 0
        && holds_only(cell, PICTURE_CONTENT, 0)
        && decode_references(&text_of(cell, 0)).trim().chars().count() <= 80
}

fn is_story_cell(cell: &Value) -> bool {
    images_in(cell, 0) > 0
        && holds_only(cell, STORY_CONTENT, 0)
        && decode_references(&text_of(cell, 0)).trim().chars().count() <= 240
}

fn is_empty_cell(cell: &Value) -> bool {
    text_of(cell, 0).trim().is_empty() && !holds_layout(cell, 0)
}

fn is_picture_row(cells: &[&Value]) -> bool {
    if cells.len() < 2 {
        return false;
    }
    let pictures = cells.iter().filter(|c| is_picture_cell(c)).count();
    if cells.iter().all(|c| is_empty_cell(c) || is_picture_cell(c)) && pictures >= 2 {
        return true;
    }
    let stories = cells.iter().filter(|c| is_story_cell(c)).count();
    cells.iter().all(|c| is_empty_cell(c) || is_story_cell(c)) && (2..=3).contains(&stories)
}

// ------------------------------------------------------------------ styles

fn style_value(node: &Value, property: &str) -> String {
    let style = decode_references(attr(node, "style"));
    let mut found = String::new();
    for declaration in style.split(';') {
        if let Some((key, value)) = declaration.split_once(':')
            && key.trim().eq_ignore_ascii_case(property)
        {
            found = value.trim().to_owned();
        }
    }
    found
}

fn css_color(value: &str) -> Option<Hsla> {
    let v = decode_references(value).trim().to_ascii_lowercase();
    let v = v.trim_end_matches("!important").trim();
    let hex = |s: &str| u32::from_str_radix(s, 16).ok();
    let rgb = |r: u32, g: u32, b: u32| -> Hsla {
        Rgba {
            r: r.min(255) as f32 / 255.,
            g: g.min(255) as f32 / 255.,
            b: b.min(255) as f32 / 255.,
            a: 1.,
        }
        .into()
    };
    if let Some(h) = v.strip_prefix('#') {
        return match h.len() {
            3 => {
                let n = hex(h)?;
                Some(rgb(((n >> 8) & 0xf) * 17, ((n >> 4) & 0xf) * 17, (n & 0xf) * 17))
            }
            6 => {
                let n = hex(h)?;
                Some(rgb(n >> 16, (n >> 8) & 0xff, n & 0xff))
            }
            _ => None,
        };
    }
    if let Some(inner) = v
        .strip_prefix("rgba(")
        .or_else(|| v.strip_prefix("rgb("))
        .and_then(|s| s.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() < 3 {
            return None;
        }
        if parts.len() == 4 && parts[3].parse::<f32>().ok()? < 0.5 {
            return None;
        }
        return Some(rgb(
            parts[0].parse().ok()?,
            parts[1].parse().ok()?,
            parts[2].parse().ok()?,
        ));
    }
    let named = match v {
        "white" => 0xffffff,
        "black" => 0x000000,
        "red" => 0xff0000,
        "green" => 0x008000,
        "blue" => 0x0000ff,
        "yellow" => 0xffff00,
        "orange" => 0xffa500,
        "gray" | "grey" => 0x808080,
        "silver" => 0xc0c0c0,
        "navy" => 0x000080,
        "maroon" => 0x800000,
        "purple" => 0x800080,
        "teal" => 0x008080,
        "whitesmoke" => 0xf5f5f5,
        "gainsboro" => 0xdcdcdc,
        "lightgray" | "lightgrey" => 0xd3d3d3,
        "darkgray" | "darkgrey" => 0xa9a9a9,
        _ => return None,
    };
    Some(rgb(named >> 16, (named >> 8) & 0xff, named & 0xff))
}

fn background_of(node: &Value) -> Option<Hsla> {
    css_color(&style_value(node, "background-color"))
        .or_else(|| {
            style_value(node, "background")
                .split_whitespace()
                .find_map(css_color)
        })
        .or_else(|| css_color(attr(node, "bgcolor")))
}

fn align_of(node: &Value) -> Option<Align> {
    if name_of(node) == "center" {
        return Some(Align::Center);
    }
    let style = style_value(node, "text-align");
    let value = if style.is_empty() {
        attr(node, "align").to_owned()
    } else {
        style
    };
    match value.trim().to_ascii_lowercase().as_str() {
        "center" | "middle" | "-webkit-center" => Some(Align::Center),
        "right" | "end" => Some(Align::End),
        "left" | "start" => Some(Align::Start),
        _ => None,
    }
}

fn has_attr(node: &Value, name: &str) -> bool {
    node["attrs"]
        .as_array()
        .is_some_and(|attrs| attrs.iter().any(|a| a["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name))))
}

/// A visible border: `border` or `border-<side>` with a width, a style that
/// draws and a colour.
fn border_of(node: &Value) -> Option<(Hsla, [bool; 4])> {
    let parse = |value: &str| -> Option<Hsla> {
        let value = value.trim().to_ascii_lowercase();
        if value.is_empty() || value.contains("none") || value.contains("hidden") {
            return None;
        }
        let tokens: Vec<&str> = value.split_whitespace().collect();
        if tokens.iter().any(|t| *t == "0" || *t == "0px") {
            return None;
        }
        tokens.iter().find_map(|t| css_color(t))
    };
    let mut sides = [false; 4];
    let mut color = None;
    if let Some(c) = parse(&style_value(node, "border")) {
        sides = [true; 4];
        color = Some(c);
    }
    for (i, side) in ["top", "right", "bottom", "left"].iter().enumerate() {
        let value = style_value(node, &format!("border-{side}"));
        if value.is_empty() {
            continue;
        }
        match parse(&value) {
            Some(c) => {
                sides[i] = true;
                color = Some(c);
            }
            None => sides[i] = false,
        }
    }
    color.filter(|_| sides.iter().any(|s| *s)).map(|c| (c, sides))
}

fn font_free_pixels(value: &str) -> Option<f32> {
    value.trim().strip_suffix("px")?.trim().parse().ok()
}

fn pixels(value: &str, limit: f32) -> f32 {
    value
        .trim()
        .trim_end_matches("px")
        .parse::<f32>()
        .map(|v| v.clamp(0., limit))
        .unwrap_or(0.)
}

fn padding_of(node: &Value) -> [f32; 4] {
    let mut sides = [0.; 4];
    let all: Vec<f32> = style_value(node, "padding")
        .split_whitespace()
        .map(|p| pixels(p, 48.))
        .collect();
    match all.as_slice() {
        [a] => sides = [*a; 4],
        [v, h] => sides = [*v, *h, *v, *h],
        [t, h, b] => sides = [*t, *h, *b, *h],
        [t, r, b, l] => sides = [*t, *r, *b, *l],
        _ => {}
    }
    for (i, side) in ["top", "right", "bottom", "left"].iter().enumerate() {
        let v = style_value(node, &format!("padding-{side}"));
        if !v.is_empty() {
            sides[i] = pixels(&v, 48.);
        }
    }
    sides
}

fn luminance(c: Hsla) -> f32 {
    let rgba: Rgba = c.into();
    let ch = |v: f32| {
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(rgba.r) + 0.7152 * ch(rgba.g) + 0.0722 * ch(rgba.b)
}

fn contrast(a: Hsla, b: Hsla) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    let (hi, lo) = if x > y { (x, y) } else { (y, x) };
    (hi + 0.05) / (lo + 0.05)
}

/// The sender's text colour on its background when it reads there, else near
/// black or white.
fn readable_on(bg: Hsla, fg: Option<Hsla>) -> Hsla {
    if let Some(fg) = fg
        && contrast(fg, bg) >= 3.
    {
        return fg;
    }
    let white = gpui_kit::white();
    if contrast(white, bg) >= 3. {
        white
    } else {
        gpui_kit::rgb(0x1a1a1a).into()
    }
}

/// Link blue that reads on `bg`: the theme's, else Mail's blue for a light
/// or a dark sender background.
fn link_on(link: Hsla, bg: Hsla) -> Hsla {
    if contrast(link, bg) >= 3. {
        return link;
    }
    let light_bg: Hsla = gpui_kit::rgb(0x0058d0).into();
    let dark_bg: Hsla = gpui_kit::rgb(0x5cb3ff).into();
    let best = if contrast(light_bg, bg) >= contrast(dark_bg, bg) { light_bg } else { dark_bg };
    if contrast(best, bg) >= 3. { best } else { readable_on(bg, None) }
}

// -------------------------------------------------------- values, checked

const NAMED_REFERENCES: &[(&str, &str)] = &[
    ("amp", "&"), ("quot", "\""), ("apos", "'"), ("lt", "<"), ("gt", ">"), ("sol", "/"),
    ("colon", ":"), ("nbsp", "\u{a0}"), ("ensp", " "), ("emsp", " "), ("thinsp", " "),
    ("mdash", "—"), ("ndash", "–"), ("hellip", "…"), ("bull", "•"), ("lsquo", "‘"),
    ("rsquo", "’"), ("ldquo", "“"), ("rdquo", "”"), ("middot", "·"), ("copy", "©"),
    ("reg", "®"), ("trade", "™"), ("deg", "°"), ("times", "×"), ("laquo", "«"),
    ("raquo", "»"), ("euro", "€"), ("pound", "£"), ("yen", "¥"), ("cent", "¢"), ("sect", "§"),
    ("zwnj", "\u{200c}"), ("zwj", "\u{200d}"), ("shy", "\u{ad}"),
];

/// Decodes the character references mail uses; an unknown one stays as
/// written. A reference never produces a control character.
pub fn decode_references(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let body_end = rest[1..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '#'))
            .map(|i| i + 1)
            .unwrap_or(rest.len());
        let body = &rest[1..body_end];
        let consumed = if rest[body_end..].starts_with(';') {
            body_end + 1
        } else {
            body_end
        };
        let decoded = if let Some(num) = body.strip_prefix('#') {
            let code = if let Some(hex) = num.strip_prefix(['x', 'X']) {
                u32::from_str_radix(hex, 16).ok()
            } else {
                num.parse::<u32>().ok()
            };
            code.and_then(char::from_u32)
                .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
                .map(String::from)
        } else {
            NAMED_REFERENCES
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(body))
                .map(|(_, v)| (*v).to_owned())
        };
        match decoded {
            Some(value) if !body.is_empty() => {
                out.push_str(&value);
                rest = &rest[consumed..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn collapse_whitespace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blank = false;
    for c in text.chars() {
        if is_undrawn(c) {
            continue;
        }
        if c.is_whitespace() && c != '\u{a0}' {
            if !blank {
                out.push(' ');
            }
            blank = true;
        } else {
            out.push(c);
            blank = false;
        }
    }
    out
}

/// Characters that draw nothing: soft hyphens, joiners, zero-width spaces.
fn is_undrawn(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{2064}' | '\u{feff}')
}

/// A link that may be followed: `mailto:`, or http(s) to a named public host.
pub fn link_target(href: &str) -> String {
    let href = decode_references(href);
    let href = href.trim();
    if href.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\') {
        return String::new();
    }
    let lower = href.to_ascii_lowercase();
    if lower.starts_with("mailto:") {
        return if href.len() > 7 { href.to_owned() } else { String::new() };
    }
    let Some(rest) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    else {
        return String::new();
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return String::new();
    }
    let host = authority.rsplit_once(':').map_or(authority, |(h, port)| {
        if port.chars().all(|c| c.is_ascii_digit()) { h } else { authority }
    });
    if is_public_host(host) { href.to_owned() } else { String::new() }
}

fn is_public_host(host: &str) -> bool {
    let host = host.trim_end_matches('.');
    if host.is_empty() || host.starts_with('[') || !host.contains('.') {
        return false;
    }
    if host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return false;
    }
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        return !(ip.is_private()
            || ip.is_loopback()
            || ip.is_link_local()
            || ip.is_unspecified()
            || ip.is_broadcast()
            || ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1]));
    }
    host.chars()
        .all(|c| c.is_alphanumeric() || c == '-' || c == '.')
}

/// Splits prose into pieces, each with the link it carries if it is a bare
/// web address.
fn split_bare_links(text: &str) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    let mut last = 0;
    let lower = text.to_ascii_lowercase();
    let mut search = 0;
    while let Some(found) = ["https://", "http://", "www."]
        .iter()
        .filter_map(|p| lower[search..].find(p).map(|i| i + search))
        .min()
    {
        let end = text[found..]
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
            .map(|i| found + i)
            .unwrap_or(text.len());
        let mut candidate = &text[found..end];
        candidate = candidate.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']']);
        let target = if candidate.to_ascii_lowercase().starts_with("www.") {
            link_target(&format!("https://{candidate}"))
        } else {
            link_target(candidate)
        };
        let stop = found + candidate.len();
        if !target.is_empty() && found >= last {
            if found > last {
                out.push((text[last..found].to_owned(), None));
            }
            out.push((candidate.to_owned(), Some(target)));
            last = stop;
        }
        search = stop.max(found + 1);
        if search >= text.len() {
            break;
        }
    }
    if last < text.len() {
        out.push((text[last..].to_owned(), None));
    }
    out
}

fn decode_data_image(src: &str) -> Option<Arc<Image>> {
    let rest = src.trim().strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    let meta = meta.to_ascii_lowercase();
    if !meta.ends_with(";base64") {
        return None;
    }
    let format = match meta.trim_end_matches(";base64") {
        "image/png" => ImageFormat::Png,
        "image/jpeg" | "image/jpg" => ImageFormat::Jpeg,
        "image/gif" => ImageFormat::Gif,
        "image/webp" => ImageFormat::Webp,
        "image/bmp" => ImageFormat::Bmp,
        _ => return None,
    };
    let payload: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload)
        .ok()?;
    if bytes.len() > 20 * 1024 * 1024 || !raster_magic(&bytes) {
        return None;
    }
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

/// Raster bytes only: an SVG or anything else claiming an image type is refused.
fn raster_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x89, b'P', b'N', b'G'])
        || bytes.starts_with(&[0xff, 0xd8, 0xff])
        || bytes.starts_with(b"GIF8")
        || (bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
        || bytes.starts_with(b"BM")
}

// -------------------------------------------------------------- plain text

/// What the sender wrote, less what nothing draws; one blank line survives a run.
fn readable_text(text: &str) -> String {
    let text: String = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| !is_undrawn(*c))
        .collect();
    let mut out = String::new();
    let mut blanks = 0;
    for line in text.lines() {
        if line.trim().is_empty() {
            blanks += 1;
            if blanks > 1 {
                continue;
            }
            out.push('\n');
        } else {
            blanks = 0;
            out.push_str(line.trim_end());
            out.push('\n');
        }
    }
    out.trim_matches('\n').to_owned()
}

fn quote_level(line: &str) -> (usize, &str) {
    let mut level = 0;
    let mut rest = line;
    loop {
        let trimmed = rest.trim_start_matches(' ');
        if let Some(r) = trimmed.strip_prefix('>') {
            level += 1;
            rest = r.strip_prefix(' ').unwrap_or(r);
        } else {
            return (level, rest);
        }
    }
}

fn plain_blocks(text: &str) -> Vec<Block> {
    // Group consecutive lines by quote level, recursively.
    fn build(lines: &[(usize, String)], base: usize) -> Vec<Block> {
        let mut blocks = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            if lines[i].0 > base {
                let start = i;
                while i < lines.len() && lines[i].0 > base {
                    i += 1;
                }
                blocks.push(Block::Quote(build(&lines[start..i], base + 1)));
                continue;
            }
            // A paragraph: lines until a blank line or a quote.
            let mut paragraph = String::new();
            while i < lines.len() && lines[i].0 == base {
                if lines[i].1.trim().is_empty() {
                    i += 1;
                    break;
                }
                if !paragraph.is_empty() {
                    paragraph.push('\n');
                }
                paragraph.push_str(&lines[i].1);
                i += 1;
            }
            if !paragraph.is_empty() {
                let spans = split_bare_links(&paragraph)
                    .into_iter()
                    .map(|(text, link)| Span {
                        text,
                        style: Inline {
                            link: link.map(Into::into),
                            ..Default::default()
                        },
                    })
                    .collect();
                blocks.push(Block::Paragraph { spans, heading: 0 });
            }
        }
        blocks
    }
    let lines: Vec<(usize, String)> = text
        .lines()
        .map(|l| {
            let (level, rest) = quote_level(l);
            (level, rest.to_owned())
        })
        .collect();
    build(&lines, 0)
}

// ---------------------------------------------------------------- drawing

/// Element ids and the text zoom while drawing one body.
struct Draw {
    n: usize,
    zoom: f32,
}

fn render_block(
    block: &Block,
    theme: &Theme,
    bg: Hsla,
    on_link: &LinkHandler,
    counter: &mut Draw,
) -> AnyElement {
    counter.n += 1;
    let id = counter.n;
    match block {
        Block::Paragraph { spans, heading } => {
            let own = spans.iter().find_map(|s| s.style.size);
            let (size, line) = match (heading, own) {
                (1..=6, Some(size)) => (size, (size * 1.35).round()),
                (1, _) => (24., 30.),
                (2, _) => (20., 26.),
                (3, _) => (17., 23.),
                (4..=6, _) => (15., 21.),
                _ => {
                    // The size most of the paragraph's text is set in.
                    let mut weights: Vec<(f32, usize)> = Vec::new();
                    for span in spans {
                        let size = span.style.size.unwrap_or(14.);
                        let n = span.text.trim().chars().count();
                        match weights.iter_mut().find(|(s, _)| *s == size) {
                            Some(entry) => entry.1 += n,
                            None => weights.push((size, n)),
                        }
                    }
                    let size = weights
                        .into_iter()
                        .max_by_key(|(_, n)| *n)
                        .map(|(s, _)| s)
                        .unwrap_or(14.);
                    (size, (size * 1.4).round())
                }
            };
            let mut text = String::new();
            let mut highlights = Vec::new();
            let mut links = Vec::new();
            let mut ranges = Vec::new();
            for span in spans {
                let start = text.len();
                text.push_str(&span.text);
                let range = start..text.len();
                let s = &span.style;
                let mut h = HighlightStyle::default();
                if s.bold || *heading > 0 || (s.size.unwrap_or(0.) >= 20.) {
                    h.font_weight = Some(FontWeight::BOLD);
                }
                if s.italic {
                    h.font_style = Some(FontStyle::Italic);
                }
                if s.underline || (s.link.is_some() && !s.no_underline) {
                    h.underline = Some(UnderlineStyle {
                        thickness: px(1.),
                        color: None,
                        wavy: false,
                    });
                }
                if s.strike {
                    h.strikethrough = Some(StrikethroughStyle {
                        thickness: px(1.),
                        color: None,
                    });
                }
                if s.mono {
                    h.background_color = Some(theme.control);
                }
                // The sender's colour only where it reads on what is behind it.
                h.color = if s.link.is_some() {
                    Some(
                        s.link_color
                            .filter(|c| contrast(*c, bg) >= 3.)
                            .unwrap_or_else(|| link_on(theme.link, bg)),
                    )
                } else {
                    s.color.filter(|c| contrast(*c, bg) >= 3.)
                };
                if h != HighlightStyle::default() {
                    highlights.push((range.clone(), h));
                }
                if let Some(link) = &s.link {
                    links.push(link.clone());
                    ranges.push(range);
                }
            }
            let styled = StyledText::new(text).with_highlights(highlights);
            let on_link = on_link.clone();
            let body: AnyElement = if links.is_empty() {
                styled.into_any_element()
            } else {
                InteractiveText::new(("p", id), styled)
                    .on_click(ranges, move |ix, window, cx| {
                        if let Some(link) = links.get(ix) {
                            on_link(link, window, cx);
                        }
                    })
                    .into_any_element()
            };
            div()
                .text_size(px(size * counter.zoom))
                .line_height(px(line * counter.zoom))
                .when(*heading > 0, |d| d.mt(px(4.)))
                .child(body)
                .into_any_element()
        }
        Block::Quote(inner) => div()
            .flex()
            .gap(px(10.))
            .child(div().w(px(3.)).flex_none().rounded_full().bg(theme.quote_bar))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .text_color(theme.accent)
                    .children(inner.iter().map(|b| render_block(b, theme, bg, on_link, counter))),
            )
            .into_any_element(),
        Block::List { ordered, start, items } => div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(items.iter().enumerate().map(|(i, item)| {
                let marker = if *ordered {
                    format!("{}.", *start as usize + i)
                } else {
                    "•".into()
                };
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        div()
                            .w(px(22.))
                            .flex_none()
                            .text_align(TextAlign::Right)
                            .text_color(theme.secondary_label)
                            .child(marker),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .children(
                                item.iter().map(|b| render_block(b, theme, bg, on_link, counter)),
                            ),
                    )
            }))
            .into_any_element(),
        Block::Pre(text) => div()
            .p(px(10.))
            .rounded(px(8.))
            .bg(theme.control)
            .font_family(MONO_FAMILIES[2])
            .text_size(px(12.5 * counter.zoom))
            .line_height(px(18. * counter.zoom))
            .child(SharedString::from(text.clone()))
            .into_any_element(),
        Block::Rule => div()
            .h(px(1.))
            .my(px(4.))
            .bg(theme.separator)
            .into_any_element(),
        Block::Image { image, width } => {
            let mut picture = img(image.clone()).max_w_full();
            if let Some(w) = width {
                picture = picture.w(px(*w));
            }
            div().max_w_full().child(picture).into_any_element()
        }
        Block::Boxed(style, inner) => {
            let [t, r, b, l] = style.padding;
            // Children keep the box's full width; alignment is the text's
            // (and an image's) inside it, never a shrink to content.
            let align = style.align;
            let button = style.is_button(inner);
            let content = div()
                .when(!button, |d| d.w_full())
                .flex()
                .flex_col()
                .gap(px(8.))
                .when_some(style.bg, |d, bg| d.bg(bg))
                .when_some(style.fg, |d, fg| d.text_color(fg))
                .pt(px(t))
                .pr(px(r))
                .pb(px(b))
                .pl(px(l))
                .rounded(px(style.radius))
                .when_some(style.width, |d, w| d.max_w(px(w)))
                .when_some(style.border, |d, (color, [t, r, b, l])| {
                    d.border_color(color)
                        .when(t, |d| d.border_t_1())
                        .when(r, |d| d.border_r_1())
                        .when(b, |d| d.border_b_1())
                        .when(l, |d| d.border_l_1())
                })
                // Said every time: GPUI passes text alignment down, and an
                // inner box's left must undo an outer box's centre.
                .text_align(match align {
                    Align::Start => TextAlign::Left,
                    Align::Center => TextAlign::Center,
                    Align::End => TextAlign::Right,
                })
                .children(inner.iter().map(|block| {
                    let element =
                        render_block(block, theme, style.bg.unwrap_or(bg), on_link, counter);
                    if button {
                        element
                    } else if matches!(block, Block::Image { .. }) {
                        div()
                            .w_full()
                            .flex()
                            .when(align == Align::Center, |d| d.justify_center())
                            .when(align == Align::End, |d| d.justify_end())
                            .child(element)
                            .into_any_element()
                    } else {
                        div().w_full().child(element).into_any_element()
                    }
                }));
            div()
                .w_full()
                .flex()
                .when(style.place == Align::Center, |d| d.justify_center())
                .when(style.place == Align::End, |d| d.justify_end())
                .child(content)
                .into_any_element()
        }
        Block::Row(columns) => div()
            .flex()
            .gap(px(12.))
            .children(columns.iter().map(|column| {
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .children(column.iter().map(|b| render_block(b, theme, bg, on_link, counter)))
            }))
            .into_any_element(),
        Block::Table(rows) => div()
            .flex()
            .flex_col()
            .border_1()
            .border_color(theme.separator)
            .rounded(px(6.))
            .overflow_hidden()
            .children(rows.iter().enumerate().map(|(ri, row)| {
                div()
                    .flex()
                    .when(ri > 0, |d| d.border_t_1().border_color(theme.separator))
                    .children(row.iter().enumerate().map(|(ci, cell)| {
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(8.))
                            .py(px(4.))
                            .when(ci > 0, |d| d.border_l_1().border_color(theme.separator))
                            .children(cell.iter().map(|b| render_block(b, theme, bg, on_link, counter)))
                    }))
            }))
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn text(s: &str) -> Value {
        json!({"type":"text","text":s})
    }
    fn el(name: &str, children: Vec<Value>) -> Value {
        json!({"type":"element","name":name,"attrs":[],"children":children})
    }

    fn styled(name: &str, attrs: &[(&str, &str)], children: Vec<Value>) -> Value {
        let attrs: Vec<Value> = attrs.iter().map(|(n, v)| json!({"name": n, "value": v})).collect();
        json!({"type":"element","name":name,"attrs":attrs,"children":children})
    }

    #[test]
    fn picture_markers_become_only_local_pictures() {
        // A 1×1 PNG.
        let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let images = vec![png.to_owned(), "https://tracker.example/pixel.png".to_owned()];
        let body = Body::from_plain_with_images("Merhaba\n[image 1]\n[image 2]\n[image 9]\nGörüşürüz", &images);
        let pictures = body.blocks.iter().filter(|b| matches!(b, Block::Image { .. })).count();
        assert_eq!(pictures, 1, "only the picture already here as data; never a remote one");
        let text: String = body
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::Paragraph { spans, .. } => Some(spans.iter().map(|s| s.text.as_str()).collect::<String>()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("|");
        assert_eq!(text, "Merhaba|Görüşürüz", "markers never show as text");
    }

    #[test]
    fn a_centred_table_keeps_its_text_left() {
        // What the sanitizer makes of <table align=center style=max-width..>.
        let tree = json!({"type":"root","children":[styled("div", &[("align", "center")], vec![
            styled("div", &[("style", "max-width:560px;background:#13141c;border:1px solid #2c3048"), ("data-table", "")], vec![
                styled("div", &[("style", "padding:22px 28px;border-bottom:1px solid #2c3048")], vec![text("Başlık")]),
                styled("a", &[("href", "https://example.org/go"), ("style", "display:inline-block;background:#9ece6a;color:#13141c;text-decoration:none")], vec![text("Aç")]),
            ]),
        ])]});
        let body = Body::from_tree(&tree);
        let [Block::Boxed(outer, inner)] = body.blocks.as_slice() else { panic!("one outer box") };
        assert!(outer.align == Align::Center);
        let [Block::Boxed(card, rows)] = inner.as_slice() else { panic!("the card") };
        assert!(card.place == Align::Center, "the table sits in the middle");
        assert!(card.align == Align::Start, "its text does not");
        assert_eq!(card.width, Some(560.));
        assert!(card.border.is_some());
        let [Block::Boxed(header, _), Block::Boxed(button, label)] = rows.as_slice() else { panic!("header and button") };
        assert_eq!(header.border.map(|(_, sides)| sides), Some([false, false, true, false]));
        assert!(button.place == Align::Start && button.is_button(label));
        let [Block::Paragraph { spans, .. }] = label.as_slice() else { panic!("label") };
        assert!(spans[0].style.no_underline && spans[0].style.link_color.is_some());
    }

    #[test]
    fn references_decode_without_controls() {
        assert_eq!(decode_references("a &amp; b &#x41;&#65; &unknown; &#0;"), "a & b AA &unknown; &#0;");
    }

    #[test]
    fn links_only_to_public_hosts() {
        assert_eq!(link_target("https://example.org/x"), "https://example.org/x");
        assert_eq!(link_target("mailto:a@b.org"), "mailto:a@b.org");
        assert_eq!(link_target("http://127.0.0.1/x"), "");
        assert_eq!(link_target("http://192.168.1.1/"), "");
        assert_eq!(link_target("https://localhost/"), "");
        assert_eq!(link_target("javascript:alert(1)"), "");
        assert_eq!(link_target("https://user@example.org/"), "");
        assert_eq!(link_target("file:///etc/passwd"), "");
    }

    #[test]
    fn bare_addresses_become_links() {
        let parts = split_bare_links("see https://example.org/a. ok");
        assert_eq!(parts[1].1.as_deref(), Some("https://example.org/a"));
        assert_eq!(parts[1].0, "https://example.org/a");
    }

    #[test]
    fn paragraphs_and_breaks() {
        let tree = json!({"type":"root","children":[el("p", vec![text("Hello  "), el("b", vec![text("world")]), el("br", vec![]), text("next")]), el("p", vec![text("two")])]});
        let body = Body::from_tree(&tree);
        assert_eq!(body.blocks.len(), 2);
        if let Block::Paragraph { spans, .. } = &body.blocks[0] {
            let all: String = spans.iter().map(|s| s.text.as_str()).collect();
            assert_eq!(all, "Hello world\nnext");
            assert!(spans.iter().any(|s| s.style.bold && s.text == "world"));
        } else {
            panic!("paragraph expected");
        }
    }

    #[test]
    fn layout_tables_flatten() {
        let tree = json!({"type":"root","children":[el("table", vec![el("tr", vec![el("td", vec![el("p", vec![text("one")])])]), el("tr", vec![el("td", vec![el("p", vec![text("two")])])])])]});
        let body = Body::from_tree(&tree);
        assert!(body.blocks.iter().all(|b| !matches!(b, Block::Table(_))));
    }

    #[test]
    fn remote_and_svg_images_are_dropped() {
        assert!(decode_data_image("https://tracker.example/x.png").is_none());
        let svg = base64::engine::general_purpose::STANDARD.encode("<svg/>");
        assert!(decode_data_image(&format!("data:image/png;base64,{svg}")).is_none());
    }

    #[test]
    fn plain_quotes_nest() {
        let body = Body::from_plain("Hi\n\n> quoted\n> > deeper\nback");
        assert!(matches!(body.blocks[1], Block::Quote(_)));
    }
}
