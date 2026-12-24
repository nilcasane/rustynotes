use super::{Kind, Span, spans};
use pulldown_cmark::{Alignment, Event, LinkType, Options, Parser, Tag};
use std::ops::Range;

#[derive(Clone, Debug)]
pub struct Link {
    pub label: Range<usize>,
    pub url: Range<usize>,
}

pub struct Table {
    pub range: Range<usize>,
    pub rows: Vec<Vec<Range<usize>>>,
    pub align: Vec<Alignment>,
    pub header: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TableAction {
    InsertRow,
    InsertColumn,
    DeleteRow,
    DeleteColumn,
    HideHeader,
    ShowHeader,
    Promote,
    Left,
    Center,
    Right,
    DeleteTable,
}

impl Table {
    pub fn contains(&self, text: &str, head: usize) -> bool {
        self.range.contains(&head) || (head == self.range.end && !text[..head].ends_with('\n'))
    }
    fn cell(&self, head: usize) -> (usize, usize) {
        let mut best = (usize::MAX, 0, 0);
        for (i, row) in self.rows.iter().enumerate().skip(usize::from(!self.header)) {
            for (j, cell) in row.iter().enumerate() {
                best = best.min((head.abs_diff(head.clamp(cell.start, cell.end)), i, j));
            }
        }
        (best.1, best.2)
    }
    pub fn allows(&self, action: TableAction, head: usize) -> bool {
        use TableAction::*;
        match action {
            DeleteColumn => self.align.len() > 1,
            DeleteRow => self.rows.len() > 1 + usize::from(!self.header),
            HideHeader => self.header,
            ShowHeader => !self.header,
            Promote => self.cell(head).0 > usize::from(!self.header),
            _ => true,
        }
    }
    pub fn apply(&self, body: &mut crate::edit::Buffer, action: TableAction) {
        use TableAction::*;
        if !self.allows(action, body.head) {
            return;
        }
        if action == DeleteTable {
            body.replace(self.range.clone(), "");
            return;
        }
        let (mut r, mut c) = self.cell(body.head);
        let mut align = self.align.clone();
        let mut rows: Vec<Vec<&str>> = self
            .rows
            .iter()
            .map(|row| row.iter().map(|cell| &body.text[cell.clone()]).collect())
            .collect();
        match action {
            InsertRow => {
                r += 1;
                rows.insert(r, vec![""; align.len()]);
            }
            InsertColumn => {
                c += 1;
                align.insert(c, Alignment::None);
                for row in &mut rows {
                    row.insert(c, "");
                }
            }
            DeleteRow => {
                rows.remove(r);
                r = r.min(rows.len() - 1);
            }
            DeleteColumn => {
                align.remove(c);
                for row in &mut rows {
                    row.remove(c);
                }
                c = c.min(align.len() - 1);
            }
            HideHeader => {
                rows.insert(0, vec![""; align.len()]);
                r += 1;
            }
            ShowHeader => {
                rows.remove(0);
                r -= 1;
            }
            Promote => {
                let row = rows.remove(r);
                if !self.header {
                    rows.remove(0);
                }
                rows.insert(0, row);
                r = 0;
            }
            Left => align[c] = Alignment::Left,
            Center => align[c] = Alignment::Center,
            Right => align[c] = Alignment::Right,
            DeleteTable => unreachable!(),
        }
        // Rewrite one table as one undoable edit, keeping raw Markdown inside each cell.
        let mut out = String::new();
        let mut caret = self.range.start;
        for (i, row) in rows.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            out.push('|');
            for (j, value) in row.iter().enumerate() {
                out.push(' ');
                if (i, j) == (r, c) {
                    caret = self.range.start + out.len();
                }
                out.push_str(value);
                out.push_str(" |");
            }
            if i == 0 {
                out.push_str("\n|");
                for a in &align {
                    out.push_str(match a {
                        Alignment::None => " --- |",
                        Alignment::Left => " :--- |",
                        Alignment::Center => " :---: |",
                        Alignment::Right => " ---: |",
                    });
                }
            }
        }
        let end = self.range.start + body.text[self.range.clone()].trim_end_matches('\n').len();
        body.replace(self.range.start..end, &out);
        body.go(caret, false);
    }
    pub fn extend(&self, body: &mut crate::edit::Buffer, column: bool) {
        let start = self.range.start;
        let raw = &body.text[self.range.clone()];
        let end = start + raw.trim_end_matches('\n').len();
        if column {
            let mut out = String::new();
            let mut at = start;
            let first_visible_line = if self.header { 0 } else { 2 };
            for (i, line) in body.text[start..end].split('\n').enumerate() {
                if i > 0 {
                    out.push('\n');
                }
                out.push_str(line);
                if !line.trim_end().ends_with('|') {
                    out.push_str(" |");
                }
                if i == first_visible_line {
                    at = start + out.len() + 1;
                }
                out.push_str(if i == 1 { " --- |" } else { "  |" });
            }
            body.replace(start..end, &out);
            body.go(at, false);
        } else {
            let row = format!("\n|{}", "  |".repeat(self.rows[0].len()));
            body.replace(end..end, &row);
            body.go(end + 3, false);
        }
    }
}

fn table(text: &str, range: Range<usize>, align: Vec<Alignment>) -> Option<Table> {
    let columns = align.len();
    let mut offset = range.start;
    let mut rows = Vec::new();
    for (i, line) in text[range.clone()].lines().enumerate() {
        let base = offset;
        offset += line.len() + 1;
        if i == 1 {
            continue;
        }
        let mut start = 0;
        let mut cells = Vec::new();
        for (at, _) in line.match_indices('|') {
            if line[..at].bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 1 {
                continue;
            }
            if start != 0 || !line[..at].trim().is_empty() {
                cells.push(base + start..base + at);
            }
            start = at + 1;
        }
        if !line[start..].trim().is_empty() {
            cells.push(base + start..base + line.len());
        }
        if cells.len() != columns {
            return None;
        }
        for cell in &mut cells {
            // Keep any extra spaces the user types inside the editable area.
            if text[cell.clone()].starts_with(' ') {
                cell.start += 1;
            }
            if text[cell.clone()].ends_with(' ') {
                cell.end -= 1;
            }
        }
        rows.push(cells);
    }
    let header = rows.len() < 2 || rows[0].iter().any(|r| !text[r.clone()].trim().is_empty());
    (!rows.is_empty() && columns > 0).then_some(Table {
        range,
        rows,
        align,
        header,
    })
}

#[derive(Default)]
pub struct Document {
    pub tables: Vec<Table>,
    pub table_ranges: Vec<Range<usize>>,
    pub links: Vec<Link>,
    pub code: Vec<Range<usize>>,
}
impl Document {
    pub fn parse(text: &str) -> Self {
        let mut doc = Self::default();
        for (event, range) in Parser::new_ext(text, Options::ENABLE_TABLES).into_offset_iter() {
            match event {
                Event::Start(Tag::Table(cols)) => {
                    doc.table_ranges.push(range.clone());
                    if let Some(t) = table(text, range, cols) {
                        doc.tables.push(t);
                    }
                }
                Event::Start(Tag::CodeBlock(_)) => doc.code.push(range),
                Event::Start(Tag::Link {
                    link_type: LinkType::Inline,
                    ..
                }) => {
                    let raw = &text[range.clone()];
                    if let Some(mid) = raw.find("](")
                        && raw.starts_with('[')
                        && raw.ends_with(')')
                        && !raw.contains('\n')
                    {
                        doc.links.push(Link {
                            label: range.start + 1..range.start + mid,
                            url: range.start + mid + 2..range.end - 1,
                        });
                    }
                }
                _ => {}
            }
        }
        doc
    }
    pub fn intersects_table(&self, text: &str, selection: Range<usize>) -> bool {
        self.table_ranges.iter().any(|r| {
            if selection.is_empty() {
                r.contains(&selection.start)
                    || (selection.start == r.end && !text[..r.end].ends_with('\n'))
            } else {
                r.start < selection.end && selection.start < r.end
            }
        })
    }
}

// A display offset counts visible UTF-8 bytes. The buffer always retains source offsets.
pub struct Projection {
    pub source: Range<usize>,
    hidden: Vec<Range<usize>>,
}
impl Projection {
    pub fn plain(source: Range<usize>) -> Self {
        Self {
            source,
            hidden: vec![],
        }
    }
    pub fn display(&self, i: usize) -> usize {
        let end = i.clamp(self.source.start, self.source.end);
        end - self.source.start
            - self
                .hidden
                .iter()
                .map(|r| end.min(r.end).saturating_sub(r.start))
                .sum::<usize>()
    }
    pub fn original(&self, i: usize) -> usize {
        let mut at = self.source.start + i;
        for r in &self.hidden {
            if at < r.start {
                break;
            }
            if at == r.start
                && (r.end == self.source.end || r.len() > 2 && r.start != self.source.start)
            {
                break;
            }
            at += r.len();
        }
        at.min(self.source.end)
    }
    pub fn render(&mut self, text: &str, links: &[Link], head: usize) -> (String, Vec<Span>) {
        let start = self.source.start;
        let raw = &text[self.source.clone()];
        let mut runs = Vec::new();
        let mut cursor = start;
        for link in links {
            if link.label.start <= cursor || link.url.end >= self.source.end {
                continue;
            }
            self.inline(text, cursor..link.label.start - 1, head, &mut runs);
            self.hidden.push(link.label.start - 1..link.label.start);
            runs.push((link.label.clone(), Kind::Link));
            self.hidden.push(link.label.end..link.url.end + 1);
            cursor = link.url.end + 1;
        }
        self.inline(text, cursor..self.source.end, head, &mut runs);
        let mut shown = String::with_capacity(raw.len());
        let mut prev = start;
        for r in &self.hidden {
            shown.push_str(&text[prev..r.start]);
            prev = r.end;
        }
        shown.push_str(&text[prev..self.source.end]);
        // Runs and delimiters are ordered, so translating all spans takes one pass.
        let mut hidden = self.hidden.iter().peekable();
        let mut removed = 0;
        let mut translate = |at: usize| {
            while let Some(r) = hidden.next_if(|r| r.end <= at) {
                removed += r.len();
            }
            at - start - removed - hidden.peek().map_or(0, |r| at.saturating_sub(r.start))
        };
        for (r, _) in &mut runs {
            *r = translate(r.start)..translate(r.end);
        }
        (shown, runs)
    }
    fn inline(&mut self, text: &str, range: Range<usize>, head: usize, runs: &mut Vec<Span>) {
        let raw = &text[range.clone()];
        for (local, kind) in spans(raw) {
            let r = range.start + local.start..range.start + local.end;
            let marker = &text[r.clone()];
            if kind == Kind::Marker
                && !r.contains(&head)
                && head != r.end
                && (marker.trim().starts_with('#')
                    || matches!(marker, "**" | "__" | "*" | "_" | "\x60"))
            {
                let end = if marker.trim().starts_with('#') && text[r.end..].starts_with(' ') {
                    r.end + 1
                } else {
                    r.end
                };
                self.hidden.push(r.start..end);
            } else {
                runs.push((r, kind));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_offsets() {
        let text = "# Héllo **world** [site](https://a.org)";
        let doc = Document::parse(text);
        let mut map = Projection::plain(0..text.len());
        let (shown, _) = map.render(text, &doc.links, usize::MAX);
        assert_eq!(shown, "Héllo world site");
        assert_eq!(
            &text[map.original(shown.find("site").unwrap())..doc.links[0].label.end],
            "site"
        );
        assert_eq!(map.display(text.len()), shown.len());
    }
    #[test]
    fn table_commands_preserve_cell_markdown_and_undo() {
        let source = "| A | B |\n| --- | :---: |\n| α | **bold** |\n| β | z |\n";
        let mut b = crate::edit::Buffer::new(source);
        b.go(source.find('α').unwrap(), false);
        b.table();
        assert_eq!(b.text, source);
        let apply = |body: &mut crate::edit::Buffer, action| {
            Document::parse(&body.text).tables[0].apply(body, action)
        };
        apply(&mut b, TableAction::HideHeader);
        assert!(!Document::parse(&b.text).tables[0].header);
        apply(&mut b, TableAction::ShowHeader);
        assert_eq!(b.text, source);
        apply(&mut b, TableAction::DeleteColumn);
        assert!(b.text.contains("**bold**"));
        assert!(!Document::parse(&b.text).tables[0].allows(TableAction::DeleteColumn, b.head));
        apply(&mut b, TableAction::DeleteRow);
        assert!(!b.text.contains("**bold**"));
        b.undo(false);
        b.undo(false);
        assert_eq!(b.text, source);
    }
    #[test]
    fn cells_preserve_source() {
        let text = "| A | B |\n|---|---|\n| a\\|b |  |\n";
        let doc = Document::parse(text);
        let rows = &doc.tables[0].rows;
        assert_eq!(&text[rows[1][0].clone()], "a\\|b");
        assert!(rows[1][1].is_empty());
        let mut buffer = crate::edit::Buffer::new(text);
        doc.tables[0].extend(&mut buffer, true);
        let next = Document::parse(&buffer.text);
        assert_eq!(next.tables[0].rows[0].len(), 3);
        next.tables[0].extend(&mut buffer, false);
        assert_eq!(Document::parse(&buffer.text).tables[0].rows.len(), 3);
        buffer.undo(false);
        buffer.undo(false);
        assert_eq!(buffer.text, text);
    }
}
