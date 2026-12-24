//! Bounded, read-only web research over HTTPS.
//!
//! Requests require workspace trust, resolve and pin a public IP before
//! connecting, do not follow redirects, and cap the response size.

use std::io::Read;
use std::net::{IpAddr, ToSocketAddrs};
use std::process::{Command, Stdio};

const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_PAGE_CHARS: usize = 24_000;
const MAX_RESULTS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResearchResult {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserPage {
    pub url: String,
    pub title: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResearchError {
    Untrusted,
    InvalidQuery,
    InvalidUrl,
    PrivateAddress,
    Dns(String),
    Request(String),
    NoResults,
}

impl std::fmt::Display for ResearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Untrusted => write!(f, "Workspace is untrusted; web requests are blocked."),
            Self::InvalidQuery => write!(f, "Enter a non-empty search query."),
            Self::InvalidUrl => write!(f, "Only public HTTPS URLs on port 443 are supported."),
            Self::PrivateAddress => write!(f, "The website resolves to a non-public IP address."),
            Self::Dns(err) => write!(f, "Could not resolve website: {}", crate::redact(err)),
            Self::Request(err) => write!(f, "Web request failed: {}", crate::redact(err)),
            Self::NoResults => write!(f, "No readable search results were returned."),
        }
    }
}

impl std::error::Error for ResearchError {}

pub fn search(query: &str, trusted: bool) -> Result<Vec<ResearchResult>, ResearchError> {
    if !trusted {
        return Err(ResearchError::Untrusted);
    }
    let query = query.trim();
    if query.is_empty() || query.len() > 512 || query.chars().any(char::is_control) {
        return Err(ResearchError::InvalidQuery);
    }
    let url = format!(
        "https://html.duckduckgo.com/html/?q={}",
        percent_encode(query)
    );
    let html = get_public_https(&url)?;
    let results = parse_search_results(&html);
    if results.is_empty() {
        Err(ResearchError::NoResults)
    } else {
        Ok(results)
    }
}

pub fn open_page(url: &str, trusted: bool) -> Result<BrowserPage, ResearchError> {
    if !trusted {
        return Err(ResearchError::Untrusted);
    }
    let (host, _) = parse_public_https_url(url)?;
    let html = get_public_https(url)?;
    let title = extract_tag_text(&html, "title")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| host.to_string());
    let text = html_to_text(&html);
    if text.is_empty() {
        return Err(ResearchError::Request(
            "The page did not contain readable HTML or text.".into(),
        ));
    }
    Ok(BrowserPage {
        url: url.to_string(),
        title,
        text: text.chars().take(MAX_PAGE_CHARS).collect(),
    })
}

fn get_public_https(url: &str) -> Result<String, ResearchError> {
    let (host, path_and_query) = parse_public_https_url(url)?;
    let addresses = (host.as_str(), 443)
        .to_socket_addrs()
        .map_err(|e| ResearchError::Dns(e.to_string()))?;
    let mut public_ip = None;
    for address in addresses {
        if !is_public_ip(address.ip()) {
            return Err(ResearchError::PrivateAddress);
        }
        public_ip.get_or_insert(address.ip());
    }
    let ip = public_ip.ok_or_else(|| ResearchError::Dns("no addresses returned".into()))?;
    let pinned_ip = match ip {
        IpAddr::V4(ip) => ip.to_string(),
        IpAddr::V6(ip) => format!("[{ip}]"),
    };

    // `--resolve` pins the previously validated address to prevent a DNS
    // change between validation and connection from reaching private hosts.
    let mut child = Command::new("curl")
        .args([
            "--disable",
            "--silent",
            "--show-error",
            "--fail",
            "--proto",
            "=https",
            "--max-redirs",
            "0",
            "--max-time",
            "25",
            "--max-filesize",
            &MAX_RESPONSE_BYTES.to_string(),
            "--proxy",
            "",
            "--noproxy",
            "*",
            "--resolve",
            &format!("{host}:443:{pinned_ip}"),
            "--header",
            "Accept: text/html,text/plain;q=0.9,*/*;q=0.1",
            "--user-agent",
            "HostCode-Research/1.0",
            &format!("https://{host}{path_and_query}"),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| ResearchError::Request(e.to_string()))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| ResearchError::Request("Could not read response body.".into()))?;
    let mut body = Vec::new();
    let read_result = stdout
        .by_ref()
        .take((MAX_RESPONSE_BYTES + 1) as u64)
        .read_to_end(&mut body);
    drop(stdout);
    if let Err(err) = read_result {
        let _ = child.kill();
        let _ = child.wait();
        return Err(ResearchError::Request(err.to_string()));
    }
    if body.len() > MAX_RESPONSE_BYTES {
        let _ = child.kill();
        let _ = child.wait();
        return Err(ResearchError::Request(
            "The page exceeded the 1 MiB response limit.".into(),
        ));
    }
    let output = child
        .wait_with_output()
        .map_err(|e| ResearchError::Request(e.to_string()))?;
    if !output.status.success() {
        return Err(ResearchError::Request(
            String::from_utf8_lossy(&output.stderr)
                .chars()
                .take(240)
                .collect(),
        ));
    }
    String::from_utf8(body)
        .map_err(|_| ResearchError::Request("The response was not UTF-8 text.".into()))
}

fn parse_public_https_url(url: &str) -> Result<(String, String), ResearchError> {
    if url.len() > 4096 || url.chars().any(char::is_control) || url.contains('\\') {
        return Err(ResearchError::InvalidUrl);
    }
    let rest = url
        .strip_prefix("https://")
        .ok_or(ResearchError::InvalidUrl)?;
    let split = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..split];
    if authority.is_empty() || authority.contains('@') {
        return Err(ResearchError::InvalidUrl);
    }
    let host = authority
        .strip_suffix(":443")
        .unwrap_or(authority)
        .to_ascii_lowercase();
    if host.parse::<IpAddr>().is_ok()
        || host.ends_with('.')
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.is_empty()
        || !host.split('.').all(|label| valid_dns_label(label))
    {
        return Err(ResearchError::InvalidUrl);
    }
    let path_and_query = &rest[split..];
    let path_and_query = if path_and_query.is_empty() {
        "/"
    } else if path_and_query.starts_with('?') || path_and_query.starts_with('#') {
        // A URI query/fragment without a path still needs a slash before it.
        // Fragments are removed because they are not sent in HTTP requests.
        let query = path_and_query.split('#').next().unwrap_or("");
        return Ok((host, format!("/{query}")));
    } else {
        path_and_query.split('#').next().unwrap_or("/")
    };
    Ok((host, path_and_query.to_string()))
}

fn valid_dns_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && label.as_bytes()[0].is_ascii_alphanumeric()
        && label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, _, _] = ip.octets();
            !(a == 0
                || a == 10
                || a == 127
                || (a == 100 && (64..=127).contains(&b))
                || (a == 169 && b == 254)
                || (a == 172 && (16..=31).contains(&b))
                || (a == 192 && b == 168)
                || (a == 192 && b == 0)
                || (a == 198 && (b == 18 || b == 19))
                || (a == 198 && b == 51)
                || (a == 203 && b == 0)
                || a >= 224)
        }
        IpAddr::V6(ip) => {
            let segments = ip.segments();
            !(ip.is_unspecified()
                || ip.is_loopback()
                || (segments[0] & 0xe000) != 0x2000
                || (segments[0] & 0xfe00) == 0xfc00
                || (segments[0] & 0xffc0) == 0xfe80
                || ip.is_multicast()
                || ip
                    .to_ipv4_mapped()
                    .is_some_and(|mapped| is_public_ip(IpAddr::V4(mapped))))
        }
    }
}

fn parse_search_results(html: &str) -> Vec<ResearchResult> {
    let mut results = Vec::new();
    let mut rest = html;
    while results.len() < MAX_RESULTS {
        let Some(start) = rest.find("class=\"result__a\"") else {
            break;
        };
        let before = &rest[..start];
        let Some(tag_start) = before.rfind("<a") else {
            rest = &rest[start + 1..];
            continue;
        };
        let after = &rest[start..];
        let Some(tag_end) = after.find('>') else {
            break;
        };
        let open_tag = &rest[tag_start..start + tag_end];
        let Some(href) = attribute_value(open_tag, "href") else {
            rest = &after[1..];
            continue;
        };
        let title_rest = &after[tag_end + 1..];
        let Some(title_end) = title_rest.find("</a>") else {
            break;
        };
        let url = unwrap_search_url(&decode_html(href));
        let title = html_to_text(&title_rest[..title_end]);
        let snippet = extract_result_snippet(&title_rest[title_end + 4..]);
        if url.starts_with("https://") && !title.is_empty() {
            results.push(ResearchResult {
                title,
                url,
                snippet,
            });
        }
        rest = &title_rest[title_end + 4..];
    }
    results
}

fn attribute_value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let at = tag.find(&needle)? + needle.len();
    let value = &tag[at..];
    Some(&value[..value.find('"')?])
}

fn extract_result_snippet(html: &str) -> String {
    let Some(class_at) = html.find("result__snippet") else {
        return String::new();
    };
    let after_class = &html[class_at..];
    let Some(tag_start) = after_class.find('>') else {
        return String::new();
    };
    let content = &after_class[tag_start + 1..];
    let tag_end = content.find("</").unwrap_or(content.len());
    html_to_text(&content[..tag_end])
}

fn unwrap_search_url(url: &str) -> String {
    let Some((_, query)) = url.split_once("uddg=") else {
        return url.to_string();
    };
    let encoded = query.split('&').next().unwrap_or(query);
    percent_decode(encoded).unwrap_or_else(|| url.to_string())
}

fn extract_tag_text(html: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let at = html.to_ascii_lowercase().find(&open)?;
    let after_open = &html[at..];
    let start = after_open.find('>')? + 1;
    let content = &after_open[start..];
    let end = content.to_ascii_lowercase().find(&format!("</{tag}>"))?;
    Some(html_to_text(&content[..end]))
}

fn html_to_text(html: &str) -> String {
    let mut text = String::new();
    let mut skip_content = false;
    let mut chars = html.chars();
    while let Some(ch) = chars.next() {
        if ch == '<' {
            let mut tag = String::new();
            for next in chars.by_ref() {
                if next == '>' {
                    break;
                }
                tag.push(next);
            }
            let tag = tag.trim();
            let closing = tag.starts_with('/');
            let name = tag
                .trim_start_matches('/')
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if name == "script" || name == "style" {
                skip_content = !closing && !tag.ends_with('/');
            }
            if !skip_content {
                text.push(' ');
            }
        } else if !skip_content {
            text.push(ch);
        }
    }
    let out = decode_html(&text);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_html(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(at) = rest.find('&') {
        output.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|end| *end <= 12) else {
            output.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        if let Some(ch) = decoded {
            output.push(ch);
            rest = &rest[end + 1..];
        } else {
            output.push('&');
            rest = &rest[1..];
        }
    }
    output.push_str(rest);
    output
}

fn percent_encode(input: &str) -> String {
    let mut output = String::new();
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            output.push(byte as char);
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    output
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else if bytes[i] == b'+' {
            decoded.push(b' ');
            i += 1;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_validation_rejects_non_https_credentials_and_local_targets() {
        assert_eq!(
            parse_public_https_url("https://example.com/docs").unwrap(),
            ("example.com".into(), "/docs".into())
        );
        assert!(parse_public_https_url("https://example.com:443/docs").is_ok());
        for url in [
            "http://example.com",
            "https://user@example.com",
            "https://127.0.0.1/",
            "https://localhost/",
            "https://service.local/",
            "https://example.com:444/",
            "https://bad host/",
        ] {
            assert!(parse_public_https_url(url).is_err(), "accepted {url}");
        }
    }

    #[test]
    fn private_and_special_addresses_are_rejected() {
        for ip in [
            "127.0.0.1",
            "10.0.0.1",
            "172.20.1.1",
            "192.168.1.1",
            "169.254.169.254",
            "0.0.0.0",
            "224.0.0.1",
            "::1",
            "fd00::1",
            "fe80::1",
        ] {
            assert!(!is_public_ip(ip.parse().unwrap()), "accepted {ip}");
        }
        assert!(is_public_ip("8.8.8.8".parse().unwrap()));
        assert!(is_public_ip("2606:4700:4700::1111".parse().unwrap()));
    }

    #[test]
    fn search_parser_extracts_citations_and_decodes_entities() {
        let html = r#"<a class="result__a" href="https://example.com/?x=1&amp;y=2">Rust &amp; safety</a><a class="result__snippet">Useful &lt;docs&gt;</a>"#;
        let results = parse_search_results(html);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "Rust & safety");
        assert_eq!(results[0].url, "https://example.com/?x=1&y=2");
        assert_eq!(results[0].snippet, "Useful <docs>");
    }

    #[test]
    fn page_text_drops_markup_and_decodes_entities() {
        assert_eq!(
            html_to_text(
                "<p>Hello <b>Rust</b> &amp; friends</p><script>doNotRun()</script><style>.x {}</style>"
            ),
            "Hello Rust & friends"
        );
        assert_eq!(
            percent_decode("https%3A%2F%2Fexample.com%2F"),
            Some("https://example.com/".into())
        );
        assert_eq!(percent_encode("Rust lang"), "Rust%20lang");
    }

    #[test]
    fn web_requests_require_trust_before_network_access() {
        assert_eq!(search("Rust", false), Err(ResearchError::Untrusted));
        assert_eq!(
            open_page("https://example.com", false),
            Err(ResearchError::Untrusted)
        );
        assert_eq!(search("  ", true), Err(ResearchError::InvalidQuery));
    }
}
