//! Built-in themes (V2): palettes as ANSI colour codes.
//!
//! A theme maps token kinds (used by the V3 highlighter) to ANSI SGR codes.
//! `mono` emits no colour at all, for plain terminals and logs.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    StringLit,
    Comment,
    Number,
    TypeName,
    Function,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub name: &'static str,
    keyword: &'static str,
    string: &'static str,
    comment: &'static str,
    number: &'static str,
    type_name: &'static str,
    function: &'static str,
}

pub const HOST_DARK: Theme = Theme {
    name: "host-dark",
    keyword: "35",     // magenta
    string: "32",      // green
    comment: "90",     // bright black
    number: "33",      // yellow
    type_name: "36",   // cyan
    function: "34",    // blue
};

pub const HOST_LIGHT: Theme = Theme {
    name: "host-light",
    keyword: "95",
    string: "92",
    comment: "37",
    number: "93",
    type_name: "96",
    function: "94",
};

pub const MONO: Theme = Theme {
    name: "mono",
    keyword: "",
    string: "",
    comment: "",
    number: "",
    type_name: "",
    function: "",
};

pub const THEMES: [Theme; 3] = [HOST_DARK, HOST_LIGHT, MONO];

/// Look a theme up by config name; `None` for unknown names (fail-closed:
/// the caller keeps the default instead of guessing).
pub fn by_name(name: &str) -> Option<Theme> {
    THEMES.iter().copied().find(|t| t.name == name)
}

impl Theme {
    fn code(&self, kind: TokenKind) -> &'static str {
        match kind {
            TokenKind::Plain => "",
            TokenKind::Keyword => self.keyword,
            TokenKind::StringLit => self.string,
            TokenKind::Comment => self.comment,
            TokenKind::Number => self.number,
            TokenKind::TypeName => self.type_name,
            TokenKind::Function => self.function,
        }
    }

    /// Wrap `text` in this theme's colour for `kind`. Plain text and the
    /// mono theme pass through untouched (no escape bytes in logs).
    pub fn paint(&self, kind: TokenKind, text: &str) -> String {
        let code = self.code(kind);
        if code.is_empty() || text.is_empty() {
            return text.to_string();
        }
        format!("\x1b[{code}m{text}\x1b[0m")
    }

    pub fn is_mono(&self) -> bool {
        self.name == "mono"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_by_name() {
        assert_eq!(by_name("host-dark").unwrap().name, "host-dark");
        assert_eq!(by_name("mono").unwrap(), MONO);
        assert!(by_name("neon").is_none());
    }

    #[test]
    fn paint_wraps_and_resets() {
        let painted = HOST_DARK.paint(TokenKind::Keyword, "fn");
        assert_eq!(painted, "\x1b[35mfn\x1b[0m");
        assert_eq!(HOST_DARK.paint(TokenKind::Plain, "x"), "x");
    }

    #[test]
    fn mono_never_emits_escapes() {
        for kind in [TokenKind::Keyword, TokenKind::StringLit, TokenKind::Comment] {
            assert_eq!(MONO.paint(kind, "code"), "code");
        }
        assert!(MONO.is_mono());
    }
}
