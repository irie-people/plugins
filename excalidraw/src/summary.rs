//! A drawing in a few lines, for an agent: what is in it and how it hangs
//! together, without reading its JSON, which pictures make megabytes long.

use std::collections::{BTreeMap, HashMap};

use serde_json::Value;

/// The lines the outline keeps unless asked for all.
pub const SHORT: usize = 120;

/// Whether an element is in full, as Excalidraw saves one, or only the
/// fields an agent gave, which a page fills in when it opens the drawing.
pub fn is_full(e: &Value) -> bool {
    e.get("id").is_some_and(Value::is_string)
        && e.get("seed").is_some_and(Value::is_number)
        && e.get("version").is_some_and(Value::is_number)
}

fn num(e: &Value, k: &str) -> f64 {
    e.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

fn s<'a>(e: &'a Value, k: &str) -> &'a str {
    e.get(k).and_then(Value::as_str).unwrap_or("")
}

/// Text on one line, cut to n characters.
fn short(t: &str, n: usize) -> String {
    let one = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= n {
        one
    } else {
        format!("{}…", one.chars().take(n).collect::<String>())
    }
}

/// The outline of a drawing's JSON; at most max lines, 0 for all.
/// How a line names an element: by its id, or as waiting to be drawn in
/// full when it was given in short with none.
fn tag(e: &Value) -> String {
    match e.get("id").and_then(Value::as_str) {
        Some(id) if !id.is_empty() => format!("(id {id})"),
        _ => "(waiting to be drawn)".into(),
    }
}

pub fn outline(name: &str, v: &Value, max: usize) -> String {
    let all: Vec<&Value> = v
        .get("elements")
        .and_then(Value::as_array)
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    let live: Vec<&Value> = all
        .iter()
        .copied()
        .filter(|e| !e.get("isDeleted").and_then(Value::as_bool).unwrap_or(false))
        .collect();
    let pending = live.iter().filter(|e| !is_full(e)).count();
    let byid: HashMap<&str, &Value> = live
        .iter()
        .filter_map(|e| Some((e.get("id")?.as_str()?, *e)))
        .collect();

    // A shape's or an arrow's words are the text bound to it.
    let mut label: HashMap<&str, String> = HashMap::new();
    for e in &live {
        if s(e, "type") == "text"
            && let Some(c) = e.get("containerId").and_then(Value::as_str)
        {
            label.insert(c, short(s(e, "text"), 80));
        }
    }
    // A skeleton's label is a field of its own.
    for e in &live {
        if let (Some(id), Some(t)) = (
            e.get("id").and_then(Value::as_str),
            e.get("label")
                .and_then(|l| l.get("text"))
                .and_then(Value::as_str),
        ) {
            label.entry(id).or_insert_with(|| short(t, 80));
        }
    }
    // An element's words: the text bound to it, or a skeleton's label,
    // which an element in short may have with no id yet.
    let words_of = |e: &Value| -> Option<String> {
        label.get(s(e, "id")).cloned().or_else(|| {
            e.get("label")
                .and_then(|l| l.get("text"))
                .and_then(Value::as_str)
                .map(|t| short(t, 80))
        })
    };
    let named = |id: &str| -> String {
        match (label.get(id), byid.get(id)) {
            (Some(t), _) => format!("\"{t}\""),
            (None, Some(e)) if s(e, "type") == "text" => format!("\"{}\"", short(s(e, "text"), 60)),
            (None, Some(e)) if !s(e, "name").is_empty() => {
                format!("\"{}\"", short(s(e, "name"), 60))
            }
            (None, Some(e)) => format!("{} {id}", s(e, "type")),
            (None, None) => format!("{id} (not in the drawing)"),
        }
    };
    let frame_name = |id: &str| -> String {
        byid.get(id)
            .map(|f| {
                if s(f, "name").is_empty() {
                    format!("frame {id}")
                } else {
                    format!("\"{}\"", short(s(f, "name"), 40))
                }
            })
            .unwrap_or_default()
    };
    let place = |e: &Value| -> String {
        let mut p = format!("at {},{}", num(e, "x").round(), num(e, "y").round());
        let (w, h) = (num(e, "width").round(), num(e, "height").round());
        if w != 0.0 || h != 0.0 {
            p.push_str(&format!(" {w}×{h}"));
        }
        if let Some(f) = e.get("frameId").and_then(Value::as_str) {
            p.push_str(&format!(", in {}", frame_name(f)));
        }
        p
    };

    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for e in &live {
        *counts.entry(s(e, "type")).or_default() += 1;
        let (x, y) = (num(e, "x"), num(e, "y"));
        let (mut w, mut h) = (num(e, "width"), num(e, "height"));
        if let Some(pts) = e.get("points").and_then(Value::as_array) {
            for p in pts {
                if let Some(p) = p.as_array() {
                    let (px, py) = (
                        p.first().and_then(Value::as_f64).unwrap_or(0.0),
                        p.get(1).and_then(Value::as_f64).unwrap_or(0.0),
                    );
                    w = w.max(px);
                    h = h.max(py);
                    x0 = x0.min(x + px);
                    y0 = y0.min(y + py);
                }
            }
        }
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x + w);
        y1 = y1.max(y + h);
    }
    let files = v.get("files").and_then(Value::as_object);
    let pictures: usize = files.map(|f| f.len()).unwrap_or(0);
    let picture_bytes: usize = files
        .map(|f| f.values().map(|x| s(x, "dataURL").len() * 3 / 4).sum())
        .unwrap_or(0);

    let mut out: Vec<String> = Vec::new();
    let kinds: Vec<String> = counts.iter().map(|(k, n)| format!("{n} {k}")).collect();
    out.push(format!(
        "{name}: {} element{}{}",
        live.len(),
        if live.len() == 1 { "" } else { "s" },
        if kinds.is_empty() {
            String::new()
        } else {
            format!(" ({})", kinds.join(", "))
        }
    ));
    if !live.is_empty() {
        out.push(format!(
            "Spans x {} to {}, y {} to {}.",
            x0.round(),
            x1.round(),
            y0.round(),
            y1.round()
        ));
    }
    if pictures > 0 {
        out.push(format!(
            "{pictures} picture{} in the file, {} KB.",
            if pictures == 1 { "" } else { "s" },
            picture_bytes / 1024
        ));
    }
    let mermaid = match v.get("mermaid") {
        Some(Value::String(_)) => 1,
        Some(Value::Array(a)) => a.len(),
        _ => 0,
    };
    if pending > 0 || mermaid > 0 {
        let mut w = Vec::new();
        if pending > 0 {
            w.push(format!(
                "{pending} element{} given in short",
                if pending == 1 { "" } else { "s" }
            ));
        }
        if mermaid > 0 {
            w.push(format!(
                "{mermaid} Mermaid diagram{}",
                if mermaid == 1 { "" } else { "s" }
            ));
        }
        out.push(format!(
            "Waiting for a page to draw them in full: {}. Open the drawing to finish them.",
            w.join(" and ")
        ));
    }

    let mut sorted: Vec<&Value> = live.clone();
    sorted.sort_by(|a, b| {
        (num(a, "y").round() as i64, num(a, "x").round() as i64)
            .cmp(&(num(b, "y").round() as i64, num(b, "x").round() as i64))
    });

    let frames: Vec<&Value> = sorted
        .iter()
        .copied()
        .filter(|e| matches!(s(e, "type"), "frame" | "magicframe"))
        .collect();
    if !frames.is_empty() {
        out.push("Frames:".into());
        for f in &frames {
            let id = s(f, "id");
            let inside = live
                .iter()
                .filter(|e| e.get("frameId").and_then(Value::as_str) == Some(id))
                .count();
            out.push(format!(
                "  {} {} {}: {inside} element{}",
                frame_name(id),
                tag(f),
                place(f),
                if inside == 1 { "" } else { "s" }
            ));
        }
    }

    let shapes: Vec<&Value> = sorted
        .iter()
        .copied()
        .filter(|e| matches!(s(e, "type"), "rectangle" | "ellipse" | "diamond"))
        .collect();
    let (worded, bare): (Vec<&Value>, Vec<&Value>) =
        shapes.iter().partition(|e| words_of(e).is_some());
    if !worded.is_empty() {
        out.push("Shapes with words:".into());
        for e in &worded {
            out.push(format!(
                "  {} \"{}\" {} {}",
                s(e, "type"),
                words_of(e).unwrap_or_default(),
                tag(e),
                place(e)
            ));
        }
    }
    if !bare.is_empty() {
        out.push(format!(
            "{} shape{} without words.",
            bare.len(),
            if bare.len() == 1 { "" } else { "s" }
        ));
    }

    let lines: Vec<&Value> = sorted
        .iter()
        .copied()
        .filter(|e| matches!(s(e, "type"), "arrow" | "line"))
        .collect();
    if !lines.is_empty() {
        out.push("Arrows and lines:".into());
        for e in &lines {
            let end = |k: &str, skel: &str| -> Option<String> {
                e.get(k)
                    .and_then(|b| b.get("elementId"))
                    .and_then(Value::as_str)
                    .or_else(|| {
                        e.get(skel)
                            .and_then(|b| b.get("id"))
                            .and_then(Value::as_str)
                    })
                    .map(named)
            };
            let (a, b) = (end("startBinding", "start"), end("endBinding", "end"));
            let what = match (a, b) {
                (Some(a), Some(b)) => format!("{a} → {b}"),
                (Some(a), None) => format!("from {a}"),
                (None, Some(b)) => format!("to {b}"),
                (None, None) => {
                    let (x, y) = (num(e, "x"), num(e, "y"));
                    let last = e
                        .get("points")
                        .and_then(Value::as_array)
                        .and_then(|p| p.last())
                        .and_then(Value::as_array);
                    let (dx, dy) = last
                        .map(|p| {
                            (
                                p.first().and_then(Value::as_f64).unwrap_or(0.0),
                                p.get(1).and_then(Value::as_f64).unwrap_or(0.0),
                            )
                        })
                        .unwrap_or((num(e, "width"), num(e, "height")));
                    format!(
                        "loose, {},{} to {},{}",
                        x.round(),
                        y.round(),
                        (x + dx).round(),
                        (y + dy).round()
                    )
                }
            };
            let words = words_of(e).map(|t| format!(" \"{t}\"")).unwrap_or_default();
            out.push(format!("  {} {what}{words} {}", s(e, "type"), tag(e)));
        }
    }

    let texts: Vec<&Value> = sorted
        .iter()
        .copied()
        .filter(|e| {
            s(e, "type") == "text" && e.get("containerId").and_then(Value::as_str).is_none()
        })
        .collect();
    if !texts.is_empty() {
        out.push("Text on its own:".into());
        for e in &texts {
            out.push(format!(
                "  \"{}\" {} {}",
                short(s(e, "text"), 100),
                tag(e),
                place(e)
            ));
        }
    }

    let others: Vec<&Value> = sorted
        .iter()
        .copied()
        .filter(|e| matches!(s(e, "type"), "image" | "embeddable" | "iframe"))
        .collect();
    if !others.is_empty() {
        out.push("Pictures and embeds:".into());
        for e in &others {
            let link = s(e, "link");
            let extra = if link.is_empty() {
                String::new()
            } else {
                format!(" {}", short(link, 80))
            };
            out.push(format!("  {} {} {}{extra}", s(e, "type"), tag(e), place(e)));
        }
    }

    if max > 0 && out.len() > max {
        let more = out.len() - max;
        out.truncate(max);
        out.push(format!(
            "… and {more} more line{} (summary --all shows them).",
            if more == 1 { "" } else { "s" }
        ));
    }
    out.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outline_names_shapes_by_their_words() {
        let v = serde_json::json!({
            "type": "excalidraw",
            "elements": [
                {"id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 200, "height": 80, "seed": 1, "version": 1},
                {"id": "at", "type": "text", "x": 10, "y": 10, "text": "Core", "containerId": "a", "seed": 1, "version": 1},
                {"id": "b", "type": "ellipse", "x": 400, "y": 0, "width": 100, "height": 80, "seed": 1, "version": 1},
                {"id": "bt", "type": "text", "x": 410, "y": 10, "text": "Store", "containerId": "b", "seed": 1, "version": 1},
                {"id": "c", "type": "arrow", "x": 200, "y": 40, "points": [[0,0],[200,0]], "seed": 1, "version": 1,
                 "startBinding": {"elementId": "a"}, "endBinding": {"elementId": "b"}},
                {"id": "ct", "type": "text", "x": 250, "y": 30, "text": "writes", "containerId": "c", "seed": 1, "version": 1},
                {"id": "gone", "type": "rectangle", "x": 0, "y": 0, "isDeleted": true, "seed": 1, "version": 1},
                {"type": "diamond", "x": 0, "y": 300, "label": {"text": "Decide"}}
            ]
        });
        let o = outline("plan", &v, 0);
        assert!(o.starts_with("plan: 7 elements"), "{o}");
        assert!(o.contains("rectangle \"Core\" (id a) at 0,0 200×80"), "{o}");
        assert!(
            o.contains("arrow \"Core\" → \"Store\" \"writes\" (id c)"),
            "{o}"
        );
        assert!(
            o.contains("Waiting for a page to draw them in full: 1 element given in short"),
            "{o}"
        );
        assert!(!o.contains("gone"), "{o}");
    }

    #[test]
    fn elements_in_short_wait_by_their_words() {
        let v = serde_json::json!({"elements": [
            {"type": "rectangle", "id": "api", "x": 0, "y": 0, "width": 200, "height": 80, "label": {"text": "API"}},
            {"type": "ellipse", "id": "db", "x": 360, "y": 0, "width": 180, "height": 80, "label": {"text": "Database"}},
            {"type": "arrow", "x": 200, "y": 40, "start": {"id": "api"}, "end": {"id": "db"}, "label": {"text": "reads"}},
            {"type": "diamond", "x": 0, "y": 300, "width": 100, "height": 100, "label": {"text": "Decide"}},
            {"type": "text", "x": 0, "y": 140, "text": "A note"}
        ]});
        let o = outline("Plan", &v, SHORT);
        assert!(
            o.contains("rectangle \"API\" (id api) at 0,0 200×80"),
            "{o}"
        );
        assert!(
            o.contains("arrow \"API\" → \"Database\" \"reads\" (waiting to be drawn)"),
            "{o}"
        );
        assert!(
            o.contains("diamond \"Decide\" (waiting to be drawn) at 0,300"),
            "{o}"
        );
        assert!(
            o.contains("\"A note\" (waiting to be drawn) at 0,140"),
            "{o}"
        );
        assert!(!o.contains("(id )"), "{o}");
    }

    #[test]
    fn a_long_outline_is_cut() {
        let els: Vec<Value> = (0..50)
            .map(|i| serde_json::json!({"id": format!("t{i}"), "type": "text", "text": format!("note {i}"), "x": 0, "y": i * 30, "seed": 1, "version": 1}))
            .collect();
        let v = serde_json::json!({"type": "excalidraw", "elements": els});
        let o = outline("notes", &v, 10);
        assert_eq!(o.lines().count(), 11, "{o}");
        assert!(o.contains("more lines (summary --all shows them)"), "{o}");
    }
}
