//! Only shape the visible part of long plain-text documents. Keep lines intact
//! so GPUI still handles proportional fonts, bidi and soft wrapping.
use super::*;
use std::{cell::RefCell, rc::Rc};

const LINES: usize = 12;

fn starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(
            text.match_indices('\n')
                .skip(LINES - 1)
                .step_by(LINES)
                .map(|(i, _)| i + 1),
        )
        .collect()
}

fn block(starts: &[usize], index: usize, len: usize) -> Range<usize> {
    starts[index]..starts.get(index + 1).map_or(len, |next| next - 1)
}

struct Row {
    range: Range<usize>,
    layout: TextLayout,
    bounds: Bounds<Pixels>,
}

pub(in crate::ui) struct Pages {
    offsets: Vec<usize>,
    list: ListState,
    painted: Rc<RefCell<Vec<Row>>>,
}

impl Pages {
    fn new(text: &str) -> Self {
        let offsets = starts(text);
        Self {
            list: ListState::new(offsets.len(), ListAlignment::Top, px(48.)),
            offsets,
            painted: Default::default(),
        }
    }

    pub(in crate::ui) fn reindex(&mut self, text: &str) {
        self.offsets = starts(text);
        let count = self.offsets.len();
        let old = self.list.item_count();
        if count != old {
            self.list
                .splice(old.min(count)..old, count.saturating_sub(old));
        }
        self.list.remeasure();
    }

    pub(in crate::ui) fn height(&self) -> Pixels {
        self.list.viewport_bounds().size.height
    }

    pub(in crate::ui) fn position(&self, i: usize) -> Option<(Point<Pixels>, Pixels)> {
        let rows = self.painted.borrow();
        let row = rows
            .iter()
            .find(|r| r.range.start <= i && i <= r.range.end)?;
        Some((
            row.layout.position_for_index(i - row.range.start)?,
            row.layout.line_height(),
        ))
    }

    pub(in crate::ui) fn index(&self, point: Point<Pixels>) -> usize {
        let rows = self.painted.borrow();
        for r in rows.iter() {
            if point.y < r.bounds.bottom() {
                let offset = r.layout.index_for_position(point).unwrap_or_else(|i| i);
                return r.range.start + offset.min(r.range.len());
            }
        }
        rows.last().map_or(0, |row| row.range.end)
    }

    // Across an unmeasured boundary, continue by logical line and column.
    pub(in crate::ui) fn vertical(&self, b: &Buffer, p: Point<Pixels>, h: Pixels) -> usize {
        let rows = self.painted.borrow();
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
            return b.head;
        };
        let up = p.y < first.bounds.top();
        if !up && p.y < last.bounds.bottom() {
            return self.index(p);
        }
        let distance = if up {
            first.bounds.top() - p.y
        } else {
            p.y - last.bounds.bottom()
        };
        let skip = (f32::from(distance) / f32::from(h)).floor() as usize;
        let column = b.text[b.line().start..b.head].chars().count();
        let line = if up {
            b.text[..first.range.start.saturating_sub(1)]
                .rsplit('\n')
                .nth(skip)
        } else {
            b.text[(last.range.end + 1).min(b.text.len())..]
                .split('\n')
                .nth(skip)
        };
        if (up && first.range.start == 0) || (!up && last.range.end == b.text.len()) {
            return if up { 0 } else { b.text.len() };
        }
        let Some(line) = line else {
            return if up { 0 } else { b.text.len() };
        };
        let start = line.as_ptr() as usize - b.text.as_ptr() as usize;
        start
            + line
                .char_indices()
                .nth(column)
                .map_or(line.len(), |(i, _)| i)
    }
}

impl Notes {
    pub(super) fn paged_editor(
        &mut self,
        p: Palette,
        w: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        self.source = None;
        let pages = self
            .pages
            .get_or_insert_with(|| Pages::new(&self.body.text));
        let active = self.mode == Mode::Write;
        if active {
            self.layout = None;
        }
        let head = self.body.head;
        let show = active
            && !self.sidebar_focused
            && self.body.selection().is_empty()
            && w.is_window_active();
        let reveal = active && std::mem::take(&mut self.reveal);
        let target = pages.offsets.partition_point(|&start| start <= head) - 1;
        if reveal && pages.position(head).is_none() {
            pages.list.scroll_to_reveal_item(target);
        }
        let rows = pages.painted.clone();
        rows.borrow_mut().clear();
        let entity = cx.entity();
        let list = list(pages.list.clone(), move |index, _, cx| {
            let model = entity.read(cx);
            let Some(pages) = &model.pages else {
                return div().into_any_element();
            };
            let b = &model.body;
            let range = block(&pages.offsets, index, b.text.len());
            let raw = &b.text[range.clone()];
            let text = if raw.is_empty() || raw.ends_with('\n') {
                SharedString::from(format!("{raw} "))
            } else {
                SharedString::from(raw)
            };
            let sel = if active { b.selection() } else { 0..0 };
            let local = |i: usize| i.clamp(range.start, range.end) - range.start;
            let styled = styled(text, &[], local(sel.start)..local(sel.end), p);
            let layout = styled.layout().clone();
            let rows = rows.clone();
            div()
                .relative()
                .w_full()
                .child(styled)
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, _, _| {
                            rows.borrow_mut().push(Row {
                                range,
                                layout,
                                bounds,
                            });
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
                .into_any_element()
        })
        .size_full();
        let state = pages.list.clone();
        let entity = cx.entity();
        let focus = self.focus.clone();
        let rows = pages.painted.clone();
        div()
            .id("editor")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .cursor_text()
            .px(px(26.))
            .py(px(12.))
            .text_size(px(16. * self.look.scale))
            .line_height(px(26. * self.look.scale))
            .relative()
            .overflow_hidden()
            .child(list)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, w, cx| {
                        if !active {
                            return;
                        }
                        w.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );
                        let painted = rows.borrow();
                        let Some(row) = painted
                            .iter()
                            .find(|r| r.range.start <= head && head <= r.range.end)
                        else {
                            return;
                        };
                        let Some(at) = row.layout.position_for_index(head - row.range.start) else {
                            return;
                        };
                        let h = row.layout.line_height();
                        let viewport = state.viewport_bounds();
                        if show && at.y >= viewport.top() && at.y < viewport.bottom() {
                            w.paint_quad(fill(
                                Bounds::new(point(at.x, at.y + px(2.)), size(px(1.6), h - px(4.))),
                                p.accent,
                            ));
                        }
                        if reveal {
                            let delta = (at.y - viewport.top()).min(px(0.))
                                + (at.y + h - viewport.bottom()).max(px(0.));
                            if delta != px(0.) {
                                state.scroll_by(delta);
                                w.on_next_frame(move |_, cx| cx.notify(entity.entity_id()));
                            }
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e, w, cx| {
                    if s.mode == Mode::Search {
                        s.cancel(cx);
                        cx.notify()
                    } else if s.mode == Mode::Write {
                        s.mouse(e, w, cx)
                    }
                }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{block, starts};
    #[test]
    fn blocks_preserve_utf8_empty_lines_and_caret_offsets() {
        for text in [
            String::new(),
            "🌱é\n".repeat(12),
            "\n".repeat(26),
            "αβγ\n\n".repeat(100) + "end",
        ] {
            let offsets = starts(&text);
            let blocks = (0..offsets.len())
                .map(|i| &text[block(&offsets, i, text.len())])
                .collect::<Vec<_>>();
            assert_eq!(blocks.join("\n"), text);
            for i in 0..=text.len() {
                let range = block(
                    &offsets,
                    offsets.partition_point(|&start| start <= i) - 1,
                    text.len(),
                );
                assert!(range.start <= i && i <= range.end);
            }
        }
    }
}
