//! SFZ has unquoted values with spaces. A new opcode starts at a name followed by '='.
use std::borrow::Cow;

#[derive(Debug)]
pub(crate) enum Token<'a> {
    Header(&'a str),
    Opcode(&'a str, &'a str),
    Include(&'a str),
    Define(&'a str, &'a str),
}

pub(crate) fn without_comments(source: &str) -> Result<Cow<'_, str>, &'static str> {
    let source = source.trim_start_matches('\u{feff}');
    if !source.contains("//") && !source.contains("/*") {
        return Ok(Cow::Borrowed(source));
    }
    let mut result = String::new();
    let mut rest = source;
    while let Some(index) = rest.find('/') {
        result.push_str(&rest[..index]);
        rest = &rest[index..];
        if rest.starts_with("//") {
            rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
        } else if let Some(comment) = rest.strip_prefix("/*") {
            let end = comment.find("*/").ok_or("unfinished comment")?;
            result.push(' ');
            rest = &comment[end + 2..];
        } else {
            result.push('/');
            rest = &rest[1..];
        }
    }
    result.push_str(rest);
    Ok(Cow::Owned(result))
}

fn opcode(s: &str) -> Option<(&str, &str)> {
    let end = s.find(|ch: char| !ch.is_ascii_alphanumeric() && !matches!(ch, '_' | '$'))?;
    let value = s[end..].trim_start().strip_prefix('=')?.trim_start();
    (end > 0).then_some((&s[..end], value))
}

/// Accept whitespace between a filename and its next opcode, even on one line.
fn value_end(s: &str) -> usize {
    for (offset, ch) in s.char_indices() {
        if ch == '<' {
            return offset;
        }
        if ch.is_whitespace() {
            let rest = &s[offset + ch.len_utf8()..];
            if opcode(rest).is_some() || rest.starts_with("#include") {
                return offset;
            }
        }
    }
    s.len()
}

fn quoted(s: &str) -> Result<(&str, &str), &'static str> {
    s.strip_prefix('"')
        .and_then(|s| s.split_once('"'))
        .ok_or("expected a quoted path")
}

pub(crate) fn next<'a>(input: &mut &'a str) -> Result<Token<'a>, &'static str> {
    let s = input.trim_start();
    let (token, rest) = if let Some(s) = s.strip_prefix('<') {
        let (header, rest) = s.split_once('>').ok_or("unfinished header")?;
        (Token::Header(header.trim()), rest)
    } else if let Some(s) = s.strip_prefix("#include") {
        let (path, rest) = quoted(s.trim_start())?;
        (Token::Include(path), rest)
    } else if let Some(s) = s.strip_prefix("#define") {
        let (name, value) = s
            .trim()
            .split_once(char::is_whitespace)
            .ok_or("invalid definition")?;
        if !name.starts_with('$') || name.len() == 1 {
            return Err("invalid definition name");
        }
        (Token::Define(name, value.trim()), "")
    } else {
        let (name, s) = opcode(s).ok_or("invalid opcode or directive")?;
        let (value, rest) = if s.starts_with('"') {
            quoted(s)?
        } else {
            s.split_at(value_end(s))
        };
        (Token::Opcode(name, value.trim()), rest)
    };
    *input = rest.trim_start();
    Ok(token)
}
