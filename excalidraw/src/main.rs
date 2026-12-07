//! excalidraw-local: Excalidraw on this Mac. It serves Excalidraw's own
//! editor at 127.0.0.1, opens .excalidraw files where they are and saves each
//! change back to them, and lets agents add to a drawing that is open.

mod edit;
mod files;
mod serve;
mod summary;

use std::io::Read;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const DEFAULT_ADDR: &str = "127.0.0.1:8686";

const HELP: &str =
    "excalidraw-local: Excalidraw on this Mac, saving .excalidraw files where they are.

  excalidraw-local serve [--addr 127.0.0.1:8686] [--folder DIR] [--status FILE] [--allow DIR]...
      Serves Excalidraw at http://127.0.0.1:8686/. /?file=PATH opens a drawing
      and saves each change back to it, and shows changes made on disk as they
      come; / lists recent drawings and those in the folder. New drawings go
      in --folder (~/Documents/Excalidraw). --status keeps a status file for
      Irie's Helpers tab. Drawings open from your home folder, the temporary
      folders and /Volumes, and from folders --allow adds.

  excalidraw-local url FILE [--addr ADDR]   The address that opens FILE.
  excalidraw-local new FILE                 Makes an empty drawing.
  excalidraw-local add FILE [JSON|-]        Adds elements, given in short (a JSON list, from
                                            the file or stdin). A page with the drawing
                                            open draws them in full and saves.
  excalidraw-local mermaid FILE [MMD|-]     Adds a Mermaid diagram, which a page with the
                                            drawing open turns into shapes.
  excalidraw-local summary FILE [--all]     What a drawing holds, in a few lines.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("excalidraw-local: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let Some(cmd) = args.first() else {
        print!("{HELP}");
        return Ok(());
    };
    let rest = &args[1..];
    match cmd.as_str() {
        "-h" | "--help" | "help" => {
            print!("{HELP}");
            Ok(())
        }
        "-V" | "--version" => {
            println!("excalidraw-local {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "serve" => serve(rest),
        "url" => {
            let (files, flags) = split(rest, &["--addr"])?;
            let addr = addr_of(&flags)?;
            let [file] = files.as_slice() else {
                return Err("usage: excalidraw-local url FILE [--addr ADDR]".into());
            };
            let p = drawing(file, false)?;
            println!("http://{addr}/?file={}", query_escape(&p.to_string_lossy()));
            Ok(())
        }
        "new" => {
            let [file] = rest else {
                return Err("usage: excalidraw-local new FILE".into());
            };
            let p = drawing(file, true)?;
            edit::new(&p, &files::state_dir()?)?;
            println!("Made {}.", p.display());
            Ok(())
        }
        "add" => {
            let (p, text) = file_and_input(rest, "add FILE [JSON|-]")?;
            let elements = edit::elements_of(&text)?;
            let n = elements.len();
            edit::add(&p, &files::state_dir()?, elements)?;
            println!(
                "Added {n} element{} to {}. A page with it open draws them in full and saves.",
                if n == 1 { "" } else { "s" },
                p.display()
            );
            Ok(())
        }
        "mermaid" => {
            let (p, text) = file_and_input(rest, "mermaid FILE [MMD|-]")?;
            edit::mermaid(&p, &files::state_dir()?, &text)?;
            println!(
                "Added the diagram to {}. A page with it open turns it into shapes and saves.",
                p.display()
            );
            Ok(())
        }
        "summary" => {
            let (files, flags) = split(rest, &[])?;
            let all = flags.iter().any(|(k, _)| k == "--all");
            let [file] = files.as_slice() else {
                return Err("usage: excalidraw-local summary FILE [--all]".into());
            };
            let p = drawing(file, false)?;
            let (bytes, _) = files::read(&p)?;
            let v: serde_json::Value = serde_json::from_slice(&bytes)
                .map_err(|e| format!("{} isn't a drawing's JSON: {e}.", p.display()))?;
            print!(
                "{}",
                summary::outline(&files::title(&p), &v, if all { 0 } else { summary::SHORT })
            );
            Ok(())
        }
        other => Err(format!(
            "No command {other:?}: see excalidraw-local --help."
        )),
    }
}

fn serve(rest: &[String]) -> Result<(), String> {
    let (extra, flags) = split(rest, &["--addr", "--folder", "--status", "--allow"])?;
    if !extra.is_empty() {
        return Err(format!(
            "serve takes no {:?}: see excalidraw-local --help.",
            extra[0]
        ));
    }
    let home = files::home_dir()?;
    let addr = addr_of(&flags)?;
    let folder = flags
        .iter()
        .rev()
        .find(|(k, _)| k == "--folder")
        .map(|(_, v)| files::expand(v, &home))
        .unwrap_or_else(|| home.join("Documents").join("Excalidraw"));
    let status = flags
        .iter()
        .rev()
        .find(|(k, _)| k == "--status")
        .map(|(_, v)| files::expand(v, &home));
    let allow: Vec<PathBuf> = flags
        .iter()
        .filter(|(k, _)| k == "--allow")
        .map(|(_, v)| files::expand(v, &home))
        .collect();
    let roots = files::Roots::new(&allow)?;
    let state = files::state_dir()?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| format!("Can't start: {e}."))?;
    rt.block_on(serve::run(serve::Options {
        addr,
        folder,
        status,
        roots,
        state,
    }))
}

/// Arguments split: the plain ones, and each --flag with its word ("" for
/// one that stands alone).
type Split = (Vec<String>, Vec<(String, String)>);

/// Splits arguments into plain ones and --flags; each flag in valued takes
/// the word after it, the rest stand alone.
fn split(args: &[String], valued: &[&str]) -> Result<Split, String> {
    let (mut plain, mut flags) = (Vec::new(), Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a.starts_with("--") {
            let (k, v) = match a.split_once('=') {
                Some((k, v)) => (k.to_string(), Some(v.to_string())),
                None => (a.clone(), None),
            };
            if valued.contains(&k.as_str()) {
                let v = match v {
                    Some(v) => v,
                    None => it
                        .next()
                        .cloned()
                        .ok_or_else(|| format!("{k} takes a value."))?,
                };
                flags.push((k, v));
            } else {
                flags.push((k, v.unwrap_or_default()));
            }
        } else {
            plain.push(a.clone());
        }
    }
    Ok((plain, flags))
}

fn addr_of(flags: &[(String, String)]) -> Result<SocketAddr, String> {
    let raw = flags
        .iter()
        .rev()
        .find(|(k, _)| k == "--addr")
        .map(|(_, v)| v.clone())
        .or_else(|| {
            std::env::var("EXCALIDRAW_LOCAL_ADDR")
                .ok()
                .filter(|v| !v.is_empty())
        })
        .unwrap_or_else(|| DEFAULT_ADDR.to_string());
    raw.parse()
        .map_err(|_| format!("{raw} isn't an address such as {DEFAULT_ADDR}."))
}

/// The drawing a command-line argument names: relative to the folder the
/// command runs in.
fn drawing(arg: &str, may_be_new: bool) -> Result<PathBuf, String> {
    let home = files::home_dir()?;
    let mut p = files::expand(arg, &home);
    if !p.is_absolute() {
        p = std::env::current_dir()
            .map_err(|e| format!("Can't tell this folder: {e}."))?
            .join(p);
    }
    files::Roots::new(&[])?.drawing(&clean(&p).to_string_lossy(), may_be_new)
}

/// A path without . and .. in it, as written: foo/../bar.excalidraw is bar.excalidraw.
fn clean(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// A drawing and the text to put in it: from a file named after it, or
/// from stdin when none is or it is -.
fn file_and_input(rest: &[String], usage: &str) -> Result<(PathBuf, String), String> {
    let (file, input) = match rest {
        [f] => (f, None),
        [f, i] => (f, Some(i.as_str())),
        _ => return Err(format!("usage: excalidraw-local {usage}")),
    };
    let p = drawing(file, true)?;
    let text = match input {
        None | Some("-") => {
            let mut s = String::new();
            std::io::stdin()
                .read_to_string(&mut s)
                .map_err(|e| format!("Can't read stdin: {e}."))?;
            s
        }
        Some(path) => {
            std::fs::read_to_string(path).map_err(|e| format!("Can't read {path}: {e}."))?
        }
    };
    Ok((p, text))
}

/// Escapes text for a URL's query: all but letters, digits, -_.~ and /.
fn query_escape(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_escape_for_a_query() {
        assert_eq!(
            query_escape("/Users/alice/Sketch 1.excalidraw"),
            "/Users/alice/Sketch%201.excalidraw"
        );
        assert_eq!(query_escape("/a/b&c=d#e+é"), "/a/b%26c%3Dd%23e%2B%C3%A9");
    }

    #[test]
    fn flags_take_their_values() {
        let args: Vec<String> = ["a", "--addr", "127.0.0.1:1", "--all", "--folder=x"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let (plain, flags) = split(&args, &["--addr", "--folder"]).unwrap();
        assert_eq!(plain, vec!["a"]);
        assert_eq!(
            flags,
            vec![
                ("--addr".into(), "127.0.0.1:1".into()),
                ("--all".into(), String::new()),
                ("--folder".into(), "x".into())
            ]
        );
    }

    #[test]
    fn paths_lose_their_dots() {
        assert_eq!(
            clean(Path::new("/a/./b/../c.excalidraw")),
            PathBuf::from("/a/c.excalidraw")
        );
    }
}
