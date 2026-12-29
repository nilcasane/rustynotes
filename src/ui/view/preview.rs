use super::*;
use markdown::{Block, Line, Preview};
use pulldown_cmark::Alignment;
use std::{cell::Cell, rc::Rc};
use unicode_segmentation::UnicodeSegmentation;

pub(in crate::ui) struct ReadingView {
    document: Preview,
    selection: Selection,
}

#[derive(Default)]
struct Selection {
    text: String,
    layouts: Vec<(Range<usize>, TextLayout)>,
    anchor: usize,
    head: usize,
    suppress_link: Rc<Cell<bool>>,
}

impl ReadingView {
    pub(in crate::ui) fn release_layouts(&mut self) {
        self.selection.layouts = Vec::new();
    }

    pub(super) fn new(source: &str) -> Self {
        Self {
            document: Preview::parse(source),
            selection: Selection::default(),
        }
    }
    pub(in crate::ui) fn select_all(&mut self) {
        self.selection.anchor = 0;
        self.selection.head = self.selection.text.len();
    }
    pub(in crate::ui) fn selected(&self) -> &str {
        &self.selection.text[self.selection.range()]
    }
    pub(in crate::ui) fn extend(&mut self, point: Point<Pixels>) -> bool {
        let s = &mut self.selection;
        let Some((index, _)) = s.hit(point) else {
            return false;
        };
        if s.head == index {
            return false;
        }
        s.suppress_link.set(true);
        s.head = index;
        true
    }
}

impl Selection {
    fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }
    fn hit(&self, pos: Point<Pixels>) -> Option<(usize, Range<usize>)> {
        let (range, layout) = self.layouts.iter().min_by_key(|(_, layout)| {
            let b = layout.bounds();
            (pos.x - pos.x.clamp(b.left(), b.right())).abs()
                + (pos.y - pos.y.clamp(b.top(), b.bottom())).abs() * 3.
        })?;
        let offset = layout.index_for_position(pos).unwrap_or_else(|i| i);
        Some((
            self.text
                .floor_char_boundary(range.start + offset.min(range.len())),
            range.clone(),
        ))
    }
    fn begin(&mut self, e: &MouseDownEvent) {
        self.suppress_link
            .set(e.modifiers.shift || e.click_count > 1);
        let Some((index, line)) = self.hit(e.position) else {
            return;
        };
        if e.click_count >= 3 {
            self.anchor = line.start;
            self.head = line.end;
        } else if e.click_count == 2 {
            let local = index
                .saturating_sub(line.start)
                .min(line.len().saturating_sub(1));
            if let Some((start, word)) = self.text[line.clone()]
                .split_word_bound_indices()
                .find(|(i, w)| local < *i + w.len())
            {
                self.anchor = line.start + start;
                self.head = self.anchor + word.len();
            }
        } else {
            if !e.modifiers.shift {
                self.anchor = index;
            }
            self.head = index;
        }
    }
    fn rich(&mut self, line: &Line, separator: char, p: Palette) -> InteractiveText {
        let id = self.layouts.len();
        // A preview is immutable. Only the screen coordinates change on redraw.
        let mut start = self.layouts.last().map_or(0, |(range, _)| range.end);
        if id > 0 && (separator == '\t' || !self.text[..start].ends_with('\n')) {
            if start == self.text.len() {
                self.text.push(separator);
            }
            start += 1;
        }
        if start == self.text.len() {
            self.text.push_str(&line.text);
        }
        let selected = self.range();
        let mut highlights = Vec::new();
        for (range, style) in &line.runs {
            let mut h = HighlightStyle::default();
            if style.bold {
                h.font_weight = Some(FontWeight::BOLD);
            }
            if style.italic {
                h.font_style = Some(FontStyle::Italic);
            }
            if style.code {
                h.background_color = Some(p.hover);
            }
            if style.strike {
                h.strikethrough = Some(StrikethroughStyle {
                    thickness: px(1.),
                    color: Some(p.muted),
                });
            }
            if style.link {
                h.color = Some(p.accent);
                h.underline = Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(p.accent),
                    wavy: false,
                });
            }
            let a = selected.start.saturating_sub(start).max(range.start);
            let b = selected.end.saturating_sub(start).min(range.end);
            if a < b {
                if range.start < a {
                    highlights.push((range.start..a, h));
                }
                highlights.push((
                    a..b,
                    HighlightStyle {
                        background_color: Some(p.accent.opacity(0.32)),
                        ..h
                    },
                ));
                if b < range.end {
                    highlights.push((b..range.end, h));
                }
            } else {
                highlights.push((range.clone(), h));
            }
        }
        let text = StyledText::new(line.text.clone())
            .with_highlights(highlights)
            .with_font_family_overrides(
                line.runs
                    .iter()
                    .filter(|(_, s)| s.code)
                    .map(|(r, _)| (r.clone(), SharedString::from("Cascadia Mono"))),
            );
        self.layouts
            .push((start..start + line.text.len(), text.layout().clone()));
        let element = InteractiveText::new(("md-text", id), text);
        if line.links.is_empty() {
            return element;
        }
        let links = std::rc::Rc::new(line.links.clone());
        let targets = links.clone();
        let suppress = self.suppress_link.clone();
        element
            .on_click(
                links.iter().map(|(r, _)| r.clone()).collect(),
                move |i, _, cx| {
                    if !suppress.get() {
                        cx.open_url(&targets[i].1)
                    }
                },
            )
            .tooltip(move |position, _, cx| {
                let (_, url) = links.iter().find(|(r, _)| r.contains(&position))?;
                Some(
                    cx.new(|_| Hint(p, i18n::t(Key::HintOpen), url.clone().into()))
                        .into(),
                )
            })
    }
}

pub(super) fn render(
    view: &mut ReadingView,
    p: Palette,
    scale: f32,
    cx: &Context<Notes>,
) -> Stateful<Div> {
    let preview = &view.document;
    let selection = &mut view.selection;
    selection.layouts.clear();
    let mut body = div()
        .id("markdown-preview")
        .cursor_text()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|s, e, w, cx| {
                if s.mode == Mode::Search {
                    s.cancel(cx);
                }
                if s.mode == Mode::Write
                    && let Some(view) = &mut s.preview
                {
                    w.focus(&s.focus, cx);
                    s.sidebar_focused = false;
                    view.selection.begin(e);
                    s.dragging = e.click_count == 1;
                    cx.notify();
                }
            }),
        )
        .flex_1()
        .min_h_0()
        .min_w_0()
        .overflow_y_scroll()
        .px(px(20.))
        .py(px(12.))
        .text_size(px(15. * scale))
        .line_height(px(23. * scale));
    if preview.0.is_empty() {
        return body.child(
            div()
                .text_color(p.muted)
                .child(i18n::t(Key::ViewNothingToPreview)),
        );
    }
    for (i, block) in preview.0.iter().enumerate() {
        match block {
            Block::Rule => body = body.child(div().my(px(14.)).h(px(1.)).bg(p.hover)),
            Block::Text(line) => {
                let mut paragraph = div().mb(px(10.)).ml(px(line.depth.min(5) as f32 * 14.));
                if line.heading > 0 {
                    let size = [26., 22., 19., 17., 16., 15.][line.heading - 1] * scale;
                    paragraph = paragraph
                        .text_size(px(size))
                        .line_height(px(size * 1.35))
                        .font_weight(FontWeight::BOLD)
                        .mt(px(if i == 0 { 0. } else { 14. }));
                }
                if line.quote {
                    paragraph = paragraph
                        .border_l_2()
                        .border_color(p.accent)
                        .pl(px(12.))
                        .text_color(p.muted);
                }
                if line.code {
                    paragraph = paragraph
                        .font_family("Cascadia Mono")
                        .text_size(px(13. * scale))
                        .bg(p.hover)
                        .rounded(px(7.))
                        .p(px(12.));
                }
                body = body.child(paragraph.child(selection.rich(line, '\n', p)));
            }
            Block::Table(cols, rows) => {
                let mut grid = div()
                    .w_full()
                    .min_w(px(cols.len() as f32 * 100. * scale))
                    .border_1()
                    .border_color(p.text.opacity(0.13))
                    .rounded(px(8.))
                    .overflow_hidden();
                let hide_header =
                    rows.len() > 1 && rows[0].iter().all(|cell| cell.text.trim().is_empty());
                for (n, row) in rows.iter().enumerate().skip(usize::from(hide_header)) {
                    let mut strip = div()
                        .flex()
                        .when(n == 0, |d| {
                            d.bg(p.selected).font_weight(FontWeight::SEMIBOLD)
                        })
                        .when(n > 0, |d| d.border_t_1().border_color(p.text.opacity(0.1)))
                        .when(n % 2 == 0 && n > 0, |d| d.bg(p.text.opacity(0.025)));
                    for (j, cell) in row.iter().enumerate() {
                        let mut box_ = div()
                            .flex_1()
                            .min_w_0()
                            .px(px(10.))
                            .py(px(6.))
                            .when(j > 0, |d| d.border_l_1().border_color(p.text.opacity(0.1)));
                        box_ = match cols.get(j) {
                            Some(Alignment::Center) => box_.text_center(),
                            Some(Alignment::Right) => box_.text_right(),
                            _ => box_,
                        };
                        strip = strip.child(box_.child(selection.rich(
                            cell,
                            if j == 0 { '\n' } else { '\t' },
                            p,
                        )));
                    }
                    grid = grid.child(strip);
                }
                body = body.child(
                    div()
                        .id(("md-table", i))
                        .overflow_x_scroll()
                        .mb(px(14.))
                        .child(grid),
                );
            }
        }
    }
    body
}
