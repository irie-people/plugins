//! Changes an agent makes to a drawing from the command line: a new one,
//! elements added in short, a Mermaid diagram. A page with the drawing open
//! sees each change at once, draws what came in short in full, and saves.

use std::path::Path;

use serde_json::Value;

use crate::files::{self, NONE, WriteError};

/// Makes an empty drawing at p, which mustn't exist yet.
pub fn new(p: &Path, state: &Path) -> Result<(), String> {
    match files::write(p, files::empty_scene().as_bytes(), NONE, state) {
        Ok(_) => Ok(()),
        Err(WriteError::Conflict(_)) => {
            Err(format!("There is a drawing at {} already.", p.display()))
        }
        Err(WriteError::Failed(e)) => Err(e),
    }
}

/// The elements a JSON text gives: a list of them, one element, or a
/// drawing's elements.
pub fn elements_of(text: &str) -> Result<Vec<Value>, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("That isn't JSON: {e}."))?;
    let list = match v {
        Value::Array(a) => a,
        Value::Object(ref o) if o.get("elements").is_some_and(Value::is_array) => {
            o["elements"].as_array().cloned().unwrap_or_default()
        }
        Value::Object(_) => vec![v],
        _ => return Err("Give a list of elements, such as [{\"type\": \"rectangle\", \"x\": 0, \"y\": 0, \"width\": 200, \"height\": 80, \"label\": {\"text\": \"Core\"}}].".into()),
    };
    for (i, e) in list.iter().enumerate() {
        if !e.get("type").is_some_and(Value::is_string) {
            return Err(format!(
                "Element {} has no \"type\", such as rectangle, ellipse, diamond, text, arrow, line or frame.",
                i + 1
            ));
        }
    }
    if list.is_empty() {
        return Err("The list has no elements in it.".into());
    }
    Ok(list)
}

/// Changes the drawing at p with change, made from what is on disk, and
/// writes it in place of that version: a page that saved in between makes
/// it read and change the drawing again. A drawing that isn't there yet
/// starts empty.
fn change(
    p: &Path,
    state: &Path,
    change: impl Fn(&mut Value) -> Result<(), String>,
) -> Result<(), String> {
    for _ in 0..5 {
        let (mut v, base) = if p.exists() {
            let (bytes, base) = files::read(p)?;
            let v: Value = serde_json::from_slice(&bytes)
                .map_err(|e| format!("{} isn't a drawing's JSON: {e}.", p.display()))?;
            (v, base)
        } else {
            (
                serde_json::from_str(&files::empty_scene()).unwrap_or_default(),
                NONE.to_string(),
            )
        };
        if v.get("type").and_then(Value::as_str) != Some("excalidraw") {
            return Err(format!(
                "{} isn't a drawing: its type isn't excalidraw.",
                p.display()
            ));
        }
        change(&mut v)?;
        let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
        match files::write(p, text.as_bytes(), &base, state) {
            Ok(_) => return Ok(()),
            Err(WriteError::Conflict(_)) => continue,
            Err(WriteError::Failed(e)) => return Err(e),
        }
    }
    Err(format!(
        "{} kept changing as this wrote it: try again.",
        p.display()
    ))
}

/// Adds elements to the end of the drawing.
pub fn add(p: &Path, state: &Path, elements: Vec<Value>) -> Result<(), String> {
    change(p, state, |v| {
        let list = v
            .as_object_mut()
            .ok_or("The drawing isn't a JSON object.")?
            .entry("elements")
            .or_insert_with(|| Value::Array(Vec::new()));
        let list = list
            .as_array_mut()
            .ok_or("The drawing's elements aren't a list.")?;
        list.extend(elements.iter().cloned());
        Ok(())
    })
}

/// Adds a Mermaid diagram for a page to turn into shapes, beside what the
/// drawing holds.
pub fn mermaid(p: &Path, state: &Path, diagram: &str) -> Result<(), String> {
    let diagram = diagram.trim();
    if diagram.is_empty() {
        return Err("The diagram is empty: give Mermaid such as flowchart LR; A --> B.".into());
    }
    change(p, state, |v| {
        let o = v
            .as_object_mut()
            .ok_or("The drawing isn't a JSON object.")?;
        let mut list = match o.remove("mermaid") {
            Some(Value::String(s)) => vec![Value::String(s)],
            Some(Value::Array(a)) => a,
            _ => Vec::new(),
        };
        list.push(Value::String(diagram.to_string()));
        o.insert("mermaid".into(), Value::Array(list));
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "excalidraw-local-edit-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn elements_come_as_a_list_one_or_a_drawing() {
        assert_eq!(
            elements_of(r#"[{"type":"text","text":"a","x":0,"y":0}]"#)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            elements_of(r#"{"type":"rectangle","x":0,"y":0}"#)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(elements_of(r#"{"type":"excalidraw","elements":[{"type":"line","x":0,"y":0},{"type":"text","text":"b","x":0,"y":0}]}"#).unwrap().len(), 2);
        assert!(elements_of(r#"[{"x":0}]"#).is_err());
        assert!(elements_of("[]").is_err());
        assert!(elements_of("nope").is_err());
    }

    #[test]
    fn adding_keeps_what_was_there() {
        let d = scratch("add");
        let p = d.join("a.excalidraw");
        new(&p, &d.join("state")).unwrap();
        assert!(new(&p, &d.join("state")).is_err(), "a second new");
        add(
            &p,
            &d.join("state"),
            elements_of(r#"[{"type":"rectangle","x":0,"y":0,"label":{"text":"A"}}]"#).unwrap(),
        )
        .unwrap();
        add(
            &p,
            &d.join("state"),
            elements_of(r#"{"type":"text","text":"B","x":0,"y":100}"#).unwrap(),
        )
        .unwrap();
        mermaid(&p, &d.join("state"), "flowchart LR\n A --> B").unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v["elements"].as_array().unwrap().len(), 2);
        assert_eq!(v["mermaid"][0], "flowchart LR\n A --> B");
        assert_eq!(v["type"], "excalidraw");
    }
}
