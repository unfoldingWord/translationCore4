//! Safe CommonMark-subset parser for BT Servant answers (#1116).
//!
//! - Raw HTML tags (`<script>`, `<img ...>`, `<a onclick=...>`) stay literal text.
//! - Markdown images `![alt](src)` degrade to plain `alt` text (no image request ever happens).
//! - Links `[label](href)` become clickable links only when `href` starts with `http://` or
//!   `https://`; any other scheme degrades to plain `label` text.

/// A parsed block in a BT Servant answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdBlock {
    Heading {
        level: u8,
        spans: Vec<MdSpan>,
    },
    Paragraph {
        quote: u8,
        spans: Vec<MdSpan>,
    },
    BulletItem {
        quote: u8,
        depth: u8,
        spans: Vec<MdSpan>,
    },
    NumberedItem {
        quote: u8,
        depth: u8,
        number: String,
        spans: Vec<MdSpan>,
    },
    CodeBlock {
        text: String,
    },
    Table {
        rows: Vec<Vec<Vec<MdSpan>>>,
    },
}

/// An inline run within a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdSpan {
    Text(String),
    Bold(String),
    Italic(String),
    BoldItalic(String),
    Code(String),
    Link { label: String, href: String },
}

#[must_use]
pub fn parse_markdown(input: &str) -> Vec<MdBlock> {
    let mut blocks = Vec::new();
    let lines: Vec<&str> = input.lines().collect();
    let mut i = 0;

    while let Some(&raw) = lines.get(i) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }
        if trimmed.starts_with("```") {
            let mut code_lines = Vec::new();
            i += 1;
            while let Some(&line) = lines.get(i) {
                if line.trim().starts_with("```") {
                    i += 1;
                    break;
                }
                code_lines.push(line);
                i += 1;
            }
            blocks.push(MdBlock::CodeBlock {
                text: code_lines.join("\n"),
            });
            continue;
        }

        if raw.contains('|') && lines.get(i + 1).is_some_and(|next| is_table_rule(next)) {
            let mut rows = Vec::new();
            rows.push(parse_table_row(raw));
            i += 2;
            while let Some(&row) = lines.get(i) {
                if row.trim().is_empty() || !row.contains('|') {
                    break;
                }
                rows.push(parse_table_row(row));
                i += 1;
            }
            blocks.push(MdBlock::Table { rows });
            continue;
        }

        let (quote, rest) = strip_quotes(raw);
        let rest_trimmed = rest.trim_start();
        if quote == 0
            && let Some((level, heading)) = parse_heading(rest_trimmed)
        {
            blocks.push(MdBlock::Heading {
                level,
                spans: parse_inlines(heading),
            });
            i += 1;
            continue;
        }

        let indent = rest.len().saturating_sub(rest_trimmed.len());
        let depth = u8::try_from(indent / 2).unwrap_or(u8::MAX);
        if let Some(item_text) = strip_bullet(rest_trimmed) {
            blocks.push(MdBlock::BulletItem {
                quote,
                depth,
                spans: parse_inlines(item_text),
            });
            i += 1;
            continue;
        }
        if let Some((number, item_text)) = strip_numbered(rest_trimmed) {
            blocks.push(MdBlock::NumberedItem {
                quote,
                depth,
                number,
                spans: parse_inlines(item_text),
            });
            i += 1;
            continue;
        }

        // Accumulate consecutive plain paragraph lines with the same quote depth.
        let mut para = rest_trimmed.to_owned();
        i += 1;
        while let Some(&next) = lines.get(i) {
            let next_t = next.trim();
            if next_t.is_empty() || next_t.starts_with("```") {
                break;
            }
            let (nq, nrest) = strip_quotes(next);
            let ntrim = nrest.trim_start();
            if nq != quote
                || (nq == 0 && parse_heading(ntrim).is_some())
                || strip_bullet(ntrim).is_some()
                || strip_numbered(ntrim).is_some()
                || (next.contains('|') && lines.get(i + 1).is_some_and(|r| is_table_rule(r)))
            {
                break;
            }
            para.push('\n');
            para.push_str(ntrim);
            i += 1;
        }
        blocks.push(MdBlock::Paragraph {
            quote,
            spans: parse_inlines(&para),
        });
    }

    blocks
}

fn strip_quotes(mut line: &str) -> (u8, &str) {
    let mut depth: u8 = 0;
    loop {
        let trimmed = line.trim_start();
        if let Some(after) = trimmed.strip_prefix('>') {
            depth = depth.saturating_add(1);
            line = after.strip_prefix(' ').unwrap_or(after);
        } else {
            return (depth, line);
        }
    }
}

fn parse_heading(line: &str) -> Option<(u8, &str)> {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) {
        let rest = line.get(hashes..)?;
        if let Some(after) = rest.strip_prefix(' ') {
            return Some((u8::try_from(hashes).unwrap_or(6), after.trim()));
        }
    }
    None
}

fn strip_bullet(line: &str) -> Option<&str> {
    line.strip_prefix("- ").or_else(|| line.strip_prefix("* "))
}

fn strip_numbered(line: &str) -> Option<(String, &str)> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 4 {
        return None;
    }
    let num = line.get(..digits)?.to_owned();
    let rest = line.get(digits..)?;
    let body = rest
        .strip_prefix(". ")
        .or_else(|| rest.strip_prefix(") "))?;
    Some((num, body))
}

fn is_table_rule(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.contains('-') {
        return false;
    }
    trimmed
        .split('|')
        .filter(|cell| !cell.trim().is_empty())
        .all(|cell| {
            let c = cell.trim().trim_start_matches(':').trim_end_matches(':');
            c.len() >= 3 && c.bytes().all(|b| b == b'-')
        })
}

fn parse_table_row(line: &str) -> Vec<Vec<MdSpan>> {
    let trimmed = line.trim();
    let inner = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    inner
        .split('|')
        .map(|cell| parse_inlines(cell.trim()))
        .collect()
}

fn is_safe_http_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

#[must_use]
pub fn parse_inlines(input: &str) -> Vec<MdSpan> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut pos = 0;

    while let Some(rest) = input.get(pos..) {
        if rest.is_empty() {
            break;
        }
        // Backslash escape: keep next char literal.
        if let Some(after) = rest.strip_prefix('\\')
            && let Some(ch) = after.chars().next()
        {
            plain.push(ch);
            pos += 1 + ch.len_utf8();
            continue;
        }
        // Inline code: `code`
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
            && let Some(code) = after.get(..end)
        {
            flush_plain(&mut plain, &mut out);
            out.push(MdSpan::Code(code.to_owned()));
            pos += 1 + end + 1;
            continue;
        }
        // Image `![alt](url)`: degrade strictly to plain alt text.
        if let Some(after_bang) = rest.strip_prefix("![")
            && let Some((alt, _url, consumed)) = parse_bracket_paren(after_bang)
        {
            plain.push_str(alt);
            pos += 2 + consumed;
            continue;
        }
        // Link `[label](url)`: emit Link only for http(s):// URLs.
        if let Some(after_bracket) = rest.strip_prefix('[')
            && let Some((label, url, consumed)) = parse_bracket_paren(after_bracket)
        {
            let url = url.trim();
            if is_safe_http_url(url) {
                flush_plain(&mut plain, &mut out);
                out.push(MdSpan::Link {
                    label: label.to_owned(),
                    href: url.to_owned(),
                });
            } else {
                plain.push_str(label);
            }
            pos += 1 + consumed;
            continue;
        }
        // Bold + italic ***text***
        if let Some(after) = rest.strip_prefix("***")
            && let Some(end) = after.find("***")
            && let Some(inner) = after.get(..end)
            && !inner.is_empty()
        {
            flush_plain(&mut plain, &mut out);
            out.push(MdSpan::BoldItalic(inner.to_owned()));
            pos += 3 + end + 3;
            continue;
        }
        // Bold **text**
        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**")
            && let Some(inner) = after.get(..end)
            && !inner.is_empty()
        {
            flush_plain(&mut plain, &mut out);
            out.push(MdSpan::Bold(inner.to_owned()));
            pos += 2 + end + 2;
            continue;
        }
        // Italic *text*
        if let Some(after) = rest.strip_prefix('*')
            && !after.starts_with(' ')
            && let Some(end) = after.find('*')
            && let Some(inner) = after.get(..end)
            && !inner.is_empty()
        {
            flush_plain(&mut plain, &mut out);
            out.push(MdSpan::Italic(inner.to_owned()));
            pos += 1 + end + 1;
            continue;
        }
        if let Some(ch) = rest.chars().next() {
            plain.push(ch);
            pos += ch.len_utf8();
        } else {
            break;
        }
    }

    flush_plain(&mut plain, &mut out);
    out
}

fn parse_bracket_paren(after_open_bracket: &str) -> Option<(&str, &str, usize)> {
    let close_bracket = after_open_bracket.find(']')?;
    let label = after_open_bracket.get(..close_bracket)?;
    let after_bracket = after_open_bracket.get(close_bracket + 1..)?;
    let after_paren = after_bracket.strip_prefix('(')?;
    let mut depth = 1usize;
    let mut close_paren = None;
    for (idx, ch) in after_paren.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    close_paren = Some(idx);
                    break;
                }
            }
            _ => {}
        }
    }
    let close_paren = close_paren?;
    let url = after_paren.get(..close_paren)?;
    let consumed = close_bracket + 1 + 1 + close_paren + 1;
    Some((label, url, consumed))
}

fn flush_plain(plain: &mut String, out: &mut Vec<MdSpan>) {
    if !plain.is_empty() {
        out.push(MdSpan::Text(std::mem::take(plain)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_and_unsafe_links_degrade_to_plain_text() {
        let blocks = parse_markdown(
            "See ![Diagram](https://evil.example/img.png) and [bad](javascript:alert(1)) and [ok](https://example.org/help).",
        );
        assert_eq!(
            blocks,
            vec![MdBlock::Paragraph {
                quote: 0,
                spans: vec![
                    MdSpan::Text("See Diagram and bad and ".to_owned()),
                    MdSpan::Link {
                        label: "ok".to_owned(),
                        href: "https://example.org/help".to_owned(),
                    },
                    MdSpan::Text(".".to_owned()),
                ],
            }]
        );
    }

    #[test]
    fn raw_html_stays_literal() {
        let blocks = parse_markdown("<script>alert(1)</script> **bold**");
        assert_eq!(
            blocks,
            vec![MdBlock::Paragraph {
                quote: 0,
                spans: vec![
                    MdSpan::Text("<script>alert(1)</script> ".to_owned()),
                    MdSpan::Bold("bold".to_owned()),
                ],
            }]
        );
    }

    #[test]
    fn headings_lists_quotes_and_tables_parse() {
        let md = "# Title\n\n> Quoted\n\n- One\n  - Nested\n\n1. First\n\n| A | B |\n|---|---|\n| x | y |";
        let blocks = parse_markdown(md);
        assert!(matches!(
            blocks.first(),
            Some(MdBlock::Heading { level: 1, .. })
        ));
        assert!(matches!(
            blocks.get(1),
            Some(MdBlock::Paragraph { quote: 1, .. })
        ));
        assert!(matches!(
            blocks.get(2),
            Some(MdBlock::BulletItem { depth: 0, .. })
        ));
        assert!(matches!(
            blocks.get(3),
            Some(MdBlock::BulletItem { depth: 1, .. })
        ));
        assert!(matches!(blocks.get(4), Some(MdBlock::NumberedItem { .. })));
        assert!(matches!(blocks.get(5), Some(MdBlock::Table { rows }) if rows.len() == 2));
    }
}
