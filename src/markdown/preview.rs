use pulldown_cmark::{Alignment, Event, Options, Parser, Tag, TagEnd};
use std::ops::Range;

pub struct Preview(pub Vec<Block>);

pub enum Block {
    Text(Line),
    Table(Vec<Alignment>, Vec<Vec<Line>>),
    Rule,
}

#[derive(Default)]
pub struct Line {
    pub text: String,
    pub runs: Vec<(Range<usize>, Style)>,
    pub links: Vec<(Range<usize>, String)>,
    pub heading: usize,
    pub depth: usize,
    pub quote: bool,
    pub code: bool,
}
#[derive(Clone, Copy, Default)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: bool,
}
impl Line {
    fn push(&mut self, value: &str, style: Style) {
        if value.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(value);
        self.runs.push((start..self.text.len(), style));
    }
}

pub(crate) fn web_url(url: &str) -> bool {
    let Some((scheme, host)) = url.split_once("://") else {
        return false;
    };
    (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        && !host
            .split(['/', '?', '#'])
            .next()
            .unwrap_or_default()
            .is_empty()
        && !url.contains(['\\', '"', '<', '>'])
        && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

impl Preview {
    pub fn parse(source: &str) -> Self {
        let mut blocks = Vec::new();
        let mut line = Line::default();
        let mut style = Style::default();
        let mut lists = Vec::new();
        let mut quote = 0usize;
        let mut link = None;
        let mut row = Vec::new();
        let mut table = Vec::new();
        let mut columns = Vec::new();
        let flush = |line: &mut Line, blocks: &mut Vec<Block>| {
            if !line.text.is_empty() {
                blocks.push(Block::Text(std::mem::take(line)))
            }
        };
        let options =
            Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH;
        for event in Parser::new_ext(source, options) {
            line.quote = quote > 0;
            line.depth = lists.len().saturating_sub(1);
            match event {
                Event::Start(Tag::Heading { level, .. }) => line.heading = level as usize,
                Event::Start(Tag::CodeBlock(_)) => {
                    flush(&mut line, &mut blocks);
                    line.code = true;
                }
                Event::Start(Tag::BlockQuote(_)) => quote += 1,
                Event::End(TagEnd::BlockQuote(_)) => {
                    flush(&mut line, &mut blocks);
                    quote -= 1;
                }
                Event::Start(Tag::List(start)) => {
                    flush(&mut line, &mut blocks);
                    lists.push(start);
                }
                Event::End(TagEnd::List(_)) => {
                    lists.pop();
                }
                Event::Start(Tag::Item) => {
                    if let Some(Some(n)) = lists.last_mut() {
                        line.push(&format!("{n}.  "), style);
                        *n = n.saturating_add(1);
                    } else {
                        line.push("•  ", style)
                    }
                }
                Event::TaskListMarker(done) => {
                    if line.text == "•  " {
                        line = Line {
                            depth: line.depth,
                            ..Default::default()
                        };
                    }
                    line.push(if done { "☑  " } else { "☐  " }, style)
                }
                Event::Start(Tag::Strong) => style.bold = true,
                Event::End(TagEnd::Strong) => style.bold = false,
                Event::Start(Tag::Emphasis) => style.italic = true,
                Event::End(TagEnd::Emphasis) => style.italic = false,
                Event::Start(Tag::Strikethrough) => style.strike = true,
                Event::End(TagEnd::Strikethrough) => style.strike = false,
                Event::Start(Tag::Link { dest_url, .. }) if web_url(&dest_url) => {
                    link = Some((line.text.len(), dest_url.into_string()));
                    style.link = true;
                }
                Event::End(TagEnd::Link) => {
                    if let Some((start, url)) = link.take() {
                        line.links.push((start..line.text.len(), url))
                    }
                    style.link = false;
                }
                Event::Start(Tag::Table(cols)) => {
                    flush(&mut line, &mut blocks);
                    columns = cols;
                }
                Event::End(TagEnd::TableCell) => row.push(std::mem::take(&mut line)),
                Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                    table.push(std::mem::take(&mut row))
                }
                Event::End(TagEnd::Table) => blocks.push(Block::Table(
                    std::mem::take(&mut columns),
                    std::mem::take(&mut table),
                )),
                Event::Rule => {
                    flush(&mut line, &mut blocks);
                    blocks.push(Block::Rule);
                }
                Event::Text(s) | Event::Html(s) | Event::InlineHtml(s) => line.push(&s, style),
                Event::Code(s) => line.push(
                    &s,
                    Style {
                        code: true,
                        ..style
                    },
                ),
                Event::SoftBreak => line.push(" ", style),
                Event::HardBreak => line.push("\n", style),
                Event::End(
                    TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::CodeBlock,
                ) => flush(&mut line, &mut blocks),
                _ => {}
            }
        }
        flush(&mut line, &mut blocks);
        Self(blocks)
    }
}

#[test]
fn preview_links_and_tables() {
    let Preview(blocks) = Preview::parse(
        "# Héllo\n\n| A | B |\n|---|---|\n| [site](https://example.org) | [local](file:///a) |",
    );
    let [Block::Text(title), Block::Table(_, rows)] = &blocks[..] else {
        panic!()
    };
    assert_eq!(title.text, "Héllo");
    assert_eq!(rows[1][0].links[0].0, 0..4);
    assert!(rows[1][1].links.is_empty());
}
