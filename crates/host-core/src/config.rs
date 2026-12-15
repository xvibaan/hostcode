//! Editor config (V2): a tiny `key = value` file, zero dependencies.
//!
//! Unknown keys and bad values are collected as warnings instead of being
//! silently ignored, so a typo never looks like it worked.

/// Built-in theme names; `theme.rs` owns the palettes.
pub const THEME_NAMES: [&str; 3] = ["host-dark", "host-light", "mono"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub theme: String,
    pub tab_width: usize,
    pub line_numbers: bool,
    pub word_wrap: bool,
    pub show_hidden: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: "host-dark".to_string(),
            tab_width: 4,
            line_numbers: true,
            word_wrap: false,
            show_hidden: false,
        }
    }
}

impl Config {
    /// Parse `key = value` lines; `#` starts a comment. Returns the config
    /// plus one warning per line that could not be applied.
    pub fn parse(text: &str) -> (Config, Vec<String>) {
        let mut cfg = Config::default();
        let mut warnings = Vec::new();
        for (n, raw) in text.lines().enumerate() {
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                warnings.push(format!("line {}: expected `key = value`", n + 1));
                continue;
            };
            let key = key.trim();
            let value = value.trim().trim_matches('"');
            let bad = |warnings: &mut Vec<String>| {
                warnings.push(format!("line {}: bad value for {key}: {value:?}", n + 1))
            };
            match key {
                "theme" => {
                    if THEME_NAMES.contains(&value) {
                        cfg.theme = value.to_string();
                    } else {
                        bad(&mut warnings);
                    }
                }
                "tab_width" => match value.parse::<usize>() {
                    Ok(w) if (1..=16).contains(&w) => cfg.tab_width = w,
                    _ => bad(&mut warnings),
                },
                "line_numbers" | "word_wrap" | "show_hidden" => match parse_bool(value) {
                    Some(b) => match key {
                        "line_numbers" => cfg.line_numbers = b,
                        "word_wrap" => cfg.word_wrap = b,
                        _ => cfg.show_hidden = b,
                    },
                    None => bad(&mut warnings),
                },
                other => warnings.push(format!("line {}: unknown key {other:?}", n + 1)),
            }
        }
        (cfg, warnings)
    }

    /// Serialize back to the same `key = value` shape (round-trips).
    pub fn to_text(&self) -> String {
        format!(
            "# HostCode config\ntheme = {}\ntab_width = {}\nline_numbers = {}\nword_wrap = {}\nshow_hidden = {}\n",
            self.theme, self.tab_width, self.line_numbers, self.word_wrap, self.show_hidden
        )
    }
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "1" => Some(true),
        "false" | "no" | "off" | "0" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let c = Config::default();
        assert_eq!(c.theme, "host-dark");
        assert_eq!(c.tab_width, 4);
        assert!(c.line_numbers);
    }

    #[test]
    fn parse_applies_known_keys_and_comments() {
        let (c, w) = Config::parse("# mine\ntheme = host-light\ntab_width = 2 # narrow\nword_wrap = yes\n");
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(c.theme, "host-light");
        assert_eq!(c.tab_width, 2);
        assert!(c.word_wrap);
    }

    #[test]
    fn parse_warns_instead_of_silently_ignoring() {
        let (c, w) = Config::parse("theme = neon\ntab_width = 99\nbogus = 1\nno equals here\n");
        assert_eq!(c, Config::default());
        assert_eq!(w.len(), 4);
    }

    #[test]
    fn roundtrip() {
        let c = Config { theme: "mono".into(), tab_width: 8, line_numbers: false, word_wrap: true, show_hidden: true };
        let (back, w) = Config::parse(&c.to_text());
        assert!(w.is_empty());
        assert_eq!(back, c);
    }
}
