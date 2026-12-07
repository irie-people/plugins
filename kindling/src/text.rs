//! Turning the HTML in funders' descriptions into plain text. Kindling never
//! shows another site's HTML as HTML: it keeps the words and the paragraph
//! breaks, and the page escapes the rest.

/// Plain text from a fragment of HTML: tags gone, block ends as line
/// breaks, entities decoded, runs of blank lines squeezed to one.
pub fn from_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        out.push_str(&decode(&rest[..lt]));
        let after = &rest[lt..];
        // A tag starts "<a", "</" or "<!"; any other "<" is text.
        if !after[1..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '/' || c == '!')
        {
            out.push('<');
            rest = &after[1..];
            continue;
        }
        let Some(gt) = after.find('>') else {
            // A stray "<" with no tag after it is text.
            out.push_str(&decode(after));
            rest = "";
            break;
        };
        let tag = after[1..gt].trim().to_ascii_lowercase();
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        match name.as_str() {
            "br" => out.push('\n'),
            "p" | "div" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol"
            | "table" | "blockquote" => out.push_str("\n\n"),
            "li" if !tag.starts_with('/') => out.push_str("\n• "),
            "td" | "th" => out.push(' '),
            _ => {}
        }
        rest = &after[gt + 1..];
        if (name == "script" || name == "style") && !tag.starts_with('/') {
            if let Some(end) = rest.to_ascii_lowercase().find(&format!("</{name}")) {
                rest = &rest[end..];
            } else {
                rest = "";
            }
        }
    }
    out.push_str(&decode(rest));
    tidy(&out)
}

/// Paragraphs of plain text, split at blank lines.
pub fn paragraphs(text: &str) -> Vec<String> {
    text.split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect()
}

/// Decodes the entities descriptions use: the named few, and numeric ones.
fn decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        let end = after.find(';').filter(|&e| e <= 10);
        let Some(end) = end else {
            out.push('&');
            rest = &after[1..];
            continue;
        };
        let ent = &after[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            "rsquo" => Some('’'),
            "lsquo" => Some('‘'),
            "rdquo" => Some('”'),
            "ldquo" => Some('“'),
            "bull" => Some('•'),
            "hellip" => Some('…'),
            _ => {
                let n = if let Some(h) = ent.strip_prefix("#x").or(ent.strip_prefix("#X")) {
                    u32::from_str_radix(h, 16).ok()
                } else if let Some(d) = ent.strip_prefix('#') {
                    d.parse().ok()
                } else {
                    None
                };
                n.and_then(char::from_u32)
            }
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Trims each line, keeps single blank lines between paragraphs, and drops
/// leading and trailing blank lines.
fn tidy(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut blank = 0;
    for line in s.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            blank += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if blank > 0 { "\n\n" } else { "\n" });
        }
        blank = 0;
        out.push_str(&line);
    }
    out
}

/// The first `n` characters of `s`, cut at a word, with an ellipsis when
/// anything was cut.
pub fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut chars = s.chars();
    let cut: String = chars.by_ref().take(n).collect();
    let kept = if chars.next().is_some_and(char::is_whitespace) {
        cut.as_str()
    } else {
        &cut[..cut.rfind(' ').unwrap_or(cut.len())]
    };
    format!("{}…", kept.trim_end_matches([',', ';', ':', '.', ' ']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_words_and_paragraphs() {
        let html = "<p>The <b>program</b> funds&nbsp;youth&nbsp;work.</p><p>Eligible:</p><ul><li>Nonprofits</li><li>Tribes &amp; tribal groups</li></ul>Line<br>break";
        assert_eq!(
            from_html(html),
            "The program funds youth work.\n\nEligible:\n\n• Nonprofits\n• Tribes & tribal groups\n\nLine\nbreak"
        );
    }

    #[test]
    fn drops_scripts_and_styles_and_survives_junk() {
        assert_eq!(
            from_html("a<script>alert(1)</script>b<style>p{}</style>c"),
            "abc"
        );
        assert_eq!(from_html("1 < 2 & 3 > 2"), "1 < 2 & 3 > 2");
        assert_eq!(
            from_html("&#8220;quoted&#x201D; &bogus; &"),
            "“quoted” &bogus; &"
        );
        assert_eq!(from_html("tail <unclosed"), "tail <unclosed");
    }

    #[test]
    fn splits_paragraphs_and_clips() {
        assert_eq!(paragraphs("one\n\ntwo\nmore\n\n"), ["one", "two\nmore"]);
        assert_eq!(clip("short", 10), "short");
        assert_eq!(
            clip("a sentence that runs long, really", 20),
            "a sentence that runs…"
        );
    }
}
