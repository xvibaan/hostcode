//! Syntax highlighting (V3): a small original tokenizer, zero dependencies.
//!
//! Recognises comments, strings, numbers, keywords, type names and function
//! calls for Rust-like, Python-like and JS-like languages, plus Markdown
//! headings. It is a lexical highlighter, not a parser — honest scope.

use crate::theme::{Theme, TokenKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Rust,
    Python,
    JavaScript,
    Markdown,
    Plain,
}

impl Language {
    pub fn from_path(path: &str) -> Language {
        let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        match ext.as_str() {
            "rs" => Language::Rust,
            "py" => Language::Python,
            "js" | "ts" | "jsx" | "tsx" | "mjs" => Language::JavaScript,
            "md" | "markdown" => Language::Markdown,
            _ => Language::Plain,
        }
    }

    fn keywords(&self) -> &'static [&'static str] {
        match self {
            Language::Rust => &[
                "fn", "let", "mut", "pub", "struct", "enum", "impl", "trait", "match", "if",
                "else", "for", "while", "loop", "return", "use", "mod", "const", "static",
                "ref", "move", "where", "async", "await", "dyn", "crate", "self", "Self",
                "true", "false", "in", "break", "continue",
            ],
            Language::Python => &[
                "def", "class", "return", "if", "elif", "else", "for", "while", "import",
                "from", "as", "with", "try", "except", "finally", "raise", "pass", "lambda",
                "None", "True", "False", "and", "or", "not", "in", "is", "yield", "async",
                "await", "global", "nonlocal",
            ],
            Language::JavaScript => &[
                "function", "const", "let", "var", "return", "if", "else", "for", "while",
                "class", "extends", "new", "import", "from", "export", "default", "async",
                "await", "try", "catch", "throw", "typeof", "instanceof", "of", "in", "this",
                "true", "false", "null", "undefined",
            ],
            _ => &[],
        }
    }

    fn line_comment(&self) -> Option<&'static str> {
        match self {
            Language::Rust | Language::JavaScript => Some("//"),
            Language::Python => Some("#"),
            _ => None,
        }
    }
}

/// One highlighted span of a line: (kind, text). Spans cover the whole line.
pub fn tokenize_line(line: &str, lang: Language) -> Vec<(TokenKind, String)> {
    if lang == Language::Plain {
        return vec![(TokenKind::Plain, line.to_string())];
    }
    if lang == Language::Markdown {
        if line.trim_start().starts_with('#') {
            return vec![(TokenKind::Keyword, line.to_string())];
        }
        return vec![(TokenKind::Plain, line.to_string())];
    }
    let mut spans: Vec<(TokenKind, String)> = Vec::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0usize;
    let mut plain = String::new();
    let flush = |plain: &mut String, spans: &mut Vec<(TokenKind, String)>| {
        if !plain.is_empty() {
            spans.push((TokenKind::Plain, std::mem::take(plain)));
        }
    };
    while i < chars.len() {
        let rest: String = chars[i..].iter().collect();
        // Line comment eats the rest of the line.
        if let Some(marker) = lang.line_comment() {
            if rest.starts_with(marker) {
                flush(&mut plain, &mut spans);
                spans.push((TokenKind::Comment, rest));
                return spans;
            }
        }
        let c = chars[i];
        // String literal (single-line; escapes honoured).
        if c == '"' || c == '\'' || c == '`' {
            flush(&mut plain, &mut spans);
            let mut j = i + 1;
            while j < chars.len() {
                if chars[j] == '\\' {
                    j += 2;
                    continue;
                }
                if chars[j] == c {
                    j += 1;
                    break;
                }
                j += 1;
            }
            let j = j.min(chars.len());
            spans.push((TokenKind::StringLit, chars[i..j].iter().collect()));
            i = j;
            continue;
        }
        // Number literal.
        if c.is_ascii_digit() {
            flush(&mut plain, &mut spans);
            let mut j = i;
            while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '.' || chars[j] == '_') {
                j += 1;
            }
            spans.push((TokenKind::Number, chars[i..j].iter().collect()));
            i = j;
            continue;
        }
        // Identifier / keyword / type / function call.
        if c.is_alphabetic() || c == '_' {
            let mut j = i;
            while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            let word: String = chars[i..j].iter().collect();
            let kind = if lang.keywords().contains(&word.as_str()) {
                TokenKind::Keyword
            } else if word.chars().next().is_some_and(|f| f.is_uppercase()) {
                TokenKind::TypeName
            } else if chars.get(j) == Some(&'(') {
                TokenKind::Function
            } else {
                TokenKind::Plain
            };
            if kind == TokenKind::Plain {
                plain.push_str(&word);
            } else {
                flush(&mut plain, &mut spans);
                spans.push((kind, word));
            }
            i = j;
            continue;
        }
        plain.push(c);
        i += 1;
    }
    flush(&mut plain, &mut spans);
    if spans.is_empty() {
        spans.push((TokenKind::Plain, String::new()));
    }
    spans
}

/// Highlight one line with a theme (ANSI colours; mono = unchanged text).
pub fn highlight_line(line: &str, lang: Language, theme: Theme) -> String {
    tokenize_line(line, lang)
        .iter()
        .map(|(kind, text)| theme.paint(*kind, text))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{HOST_DARK, MONO};

    fn kinds(line: &str, lang: Language) -> Vec<TokenKind> {
        tokenize_line(line, lang).iter().map(|(k, _)| *k).collect()
    }

    #[test]
    fn language_from_extension() {
        assert_eq!(Language::from_path("src/main.rs"), Language::Rust);
        assert_eq!(Language::from_path("a.py"), Language::Python);
        assert_eq!(Language::from_path("a.tsx"), Language::JavaScript);
        assert_eq!(Language::from_path("README.md"), Language::Markdown);
        assert_eq!(Language::from_path("data.bin"), Language::Plain);
    }

    #[test]
    fn rust_line_tokens() {
        let spans = tokenize_line("let x: u32 = compute(42); // total", Language::Rust);
        let ks: Vec<TokenKind> = spans.iter().map(|(k, _)| *k).collect();
        assert!(ks.contains(&TokenKind::Keyword));
        assert!(ks.contains(&TokenKind::Function));
        assert!(ks.contains(&TokenKind::Number));
        assert_eq!(ks.last(), Some(&TokenKind::Comment));
        // Spans reassemble the exact line.
        let joined: String = spans.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(joined, "let x: u32 = compute(42); // total");
    }

    #[test]
    fn strings_shield_comment_markers() {
        let spans = tokenize_line("let s = \"// not a comment\";", Language::Rust);
        assert!(spans.iter().any(|(k, t)| *k == TokenKind::StringLit && t.contains("//")));
        assert!(!spans.iter().any(|(k, _)| *k == TokenKind::Comment));
    }

    #[test]
    fn python_comment_and_keyword() {
        assert_eq!(
            kinds("def f(): # go", Language::Python).first(),
            Some(&TokenKind::Keyword)
        );
        assert_eq!(
            kinds("def f(): # go", Language::Python).last(),
            Some(&TokenKind::Comment)
        );
    }

    #[test]
    fn markdown_heading_and_mono_passthrough() {
        assert_eq!(kinds("# Title", Language::Markdown), vec![TokenKind::Keyword]);
        let line = "fn main() {}";
        assert_eq!(highlight_line(line, Language::Rust, MONO), line);
        assert!(highlight_line(line, Language::Rust, HOST_DARK).contains("\x1b["));
    }

    #[test]
    fn type_names_capitalised() {
        let spans = tokenize_line("let b = Buffer::new();", Language::Rust);
        assert!(spans.iter().any(|(k, t)| *k == TokenKind::TypeName && t == "Buffer"));
    }
}
