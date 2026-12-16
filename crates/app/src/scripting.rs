//! Scripts on the chart. A script file (Pine, Luau, JavaScript or
//! TypeScript) becomes a study, compiled and run in process, sandboxed:
//! no script gets access to the computer's files or network. A `.py`
//! file left from before is not a script any more and never starts.

use crate::app::App;
use crate::chart::SavedStudy;
use opentern_series::Rgba;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    Pine,
    Luau,
    Js,
    Ts,
}

impl Lang {
    pub fn of(file: &str) -> Option<Lang> {
        if file.ends_with(".pine") {
            Some(Lang::Pine)
        } else if file.ends_with(".luau") || file.ends_with(".lua") {
            Some(Lang::Luau)
        } else if file.ends_with(".js") {
            Some(Lang::Js)
        } else if file.ends_with(".ts") {
            Some(Lang::Ts)
        } else {
            None
        }
    }

    /// The file extension, shown in the New script menu.
    pub fn ext(self) -> &'static str {
        match self {
            Lang::Pine => ".pine",
            Lang::Luau => ".luau",
            Lang::Js => ".js",
            Lang::Ts => ".ts",
        }
    }
}

/// One script on the chart.
pub struct ScriptRun {
    pub lang: Lang,
    pub file: String,
    /// The chart study, once the script has produced its first output.
    pub uid: Option<u64>,
    /// How it was saved (inputs, look, pane), to restore on first output.
    pub(crate) restore: Option<SavedStudy>,
    pub error: Option<String>,
    pub log: String,
    pub kind: String,
    pub props: serde_json::Value,
    /// The compiled script, the file's modification time and the symbol
    /// it was compiled for (`syminfo.*` is baked in).
    pub(crate) pine: Option<opentern_pine::Script>,
    /// The last compile error (the last good version keeps running).
    pub(crate) compile_error: Option<String>,
    pub(crate) mtime: Option<std::time::SystemTime>,
    pub(crate) env_key: String,
    pub(crate) checked: Option<std::time::Instant>,
}

pub fn parse_color(s: &str) -> Rgba {
    let h = s.trim().trim_start_matches('#');
    match h.len() {
        6 => u32::from_str_radix(h, 16).map(Rgba::hex).unwrap_or(Rgba::hex(0x2962FF)),
        8 => u32::from_str_radix(h, 16).map(Rgba).unwrap_or(Rgba::hex(0x2962FF)),
        _ => match s {
            "red" => Rgba::hex(0xF23645),
            "green" => Rgba::hex(0x089981),
            "orange" => Rgba::hex(0xFF9800),
            "purple" => Rgba::hex(0x9C27B0),
            "yellow" => Rgba::hex(0xFFEB3B),
            "gray" | "grey" => Rgba::hex(0x787B86),
            "white" => Rgba::hex(0xFFFFFF),
            "black" => Rgba::hex(0x363A45),
            _ => Rgba::hex(0x2962FF),
        },
    }
}

/// The study id prefixes of scripts (`pine:ideas/rsi.pine`).
const SCRIPT_IDS: [&str; 4] = ["pine", "luau", "js", "ts"];

/// Where `path` is after `from` moved to `to` (it, or something in it).
fn moved_path(path: &str, from: &str, to: &str) -> Option<String> {
    if path == from {
        Some(to.to_string())
    } else {
        path.strip_prefix(&format!("{from}/"))
            .map(|rest| format!("{to}/{rest}"))
    }
}

/// Renames study ids anywhere in a saved layout; true if any changed.
fn rewrite_ids(v: &mut serde_json::Value, id: &dyn Fn(&str) -> Option<String>) -> bool {
    match v {
        serde_json::Value::Object(m) => {
            let mut any = false;
            for (k, x) in m.iter_mut() {
                if k == "id"
                    && let Some(n) = x.as_str().and_then(id)
                {
                    *x = n.into();
                    any = true;
                } else {
                    any |= rewrite_ids(x, id);
                }
            }
            any
        }
        serde_json::Value::Array(a) => a.iter_mut().fold(false, |any, x| rewrite_ids(x, id) | any),
        _ => false,
    }
}

/// Walks the scripts folder: (script files, folders), relative paths with
/// `/`, sorted case-blind. Hidden folders are skipped; depth is capped
/// so a link loop can't run away.
pub fn scan_scripts(root: &std::path::Path) -> (Vec<String>, Vec<String>) {
    fn walk(root: &std::path::Path, rel: &str, depth: usize, files: &mut Vec<String>, dirs: &mut Vec<String>) {
        if depth > 8 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(root.join(rel)) else {
            return;
        };
        for e in rd.flatten() {
            let Ok(name) = e.file_name().into_string() else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let path = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                dirs.push(path.clone());
                walk(root, &path, depth + 1, files, dirs);
            } else if Lang::of(&name).is_some() {
                files.push(path);
            }
        }
    }
    let (mut files, mut dirs) = (Vec::new(), Vec::new());
    walk(root, "", 0, &mut files, &mut dirs);
    files.sort_by_key(|n| n.to_lowercase());
    dirs.sort_by_key(|n| n.to_lowercase());
    (files, dirs)
}

impl App {
    /// The scripts folder: the one picked in Settings → General, else
    /// `scripts` in the workspace.
    pub fn scripts_dir(&self) -> PathBuf {
        self.folders
            .scripts
            .clone()
            .unwrap_or_else(|| self.store.dir().join("scripts"))
    }

    /// Where snapshots are saved: picked in Settings → General, else
    /// `snapshots` in the workspace.
    pub fn snapshots_dir(&self) -> PathBuf {
        self.folders
            .snapshots
            .clone()
            .unwrap_or_else(|| self.store.dir().join("snapshots"))
    }

    /// Script files in the scripts folder and its subfolders, as paths
    /// relative to it ("ideas/rsi.pine"), sorted.
    pub fn script_files(&self) -> Vec<String> {
        let (files, _) = scan_scripts(&self.scripts_dir());
        files
    }

    /// The scripts folder's subfolders (relative paths, empty ones too).
    pub fn script_dirs(&self) -> Vec<String> {
        let (_, dirs) = scan_scripts(&self.scripts_dir());
        dirs
    }

    /// Puts a script on the chart.
    pub fn add_script(&mut self, file: &str) -> bool {
        self.start_script(file, None)
    }

    /// A script file or folder was renamed or moved from `from` to `to`
    /// (paths in the scripts folder): the scripts on every chart follow it,
    /// keeping their place, inputs and look, and so do the other
    /// workspaces, the saved layouts and the strategy settings.
    pub(crate) fn follow_script_move(&mut self, from: &str, to: &str) {
        let moved = |k: &str| moved_path(k, from, to);
        let id = |id: &str| {
            let (lang, file) = id.split_once(':')?;
            SCRIPT_IDS
                .contains(&lang)
                .then(|| moved(file).map(|f| format!("{lang}:{f}")))?
        };
        self.each_chart(|a| {
            for i in 0..a.scripts.len() {
                let Some(dest) = moved(&a.scripts[i].file) else {
                    continue;
                };
                let run = &mut a.scripts[i];
                run.file = dest.clone();
                if let Some(r) = &mut run.restore {
                    r.id = format!("{}:{dest}", crate::pine_host::lang_key(run.lang));
                }
                a.compile_pine(i);
            }
            for s in &mut a.chart.pending_scripts {
                if let Some(n) = id(&s.id) {
                    s.id = n;
                }
            }
        });
        for w in &mut self.ws.list {
            for c in w.saved.iter_mut().flat_map(|l| l.charts.iter_mut()) {
                for s in &mut c.studies {
                    if let Some(n) = id(&s.id) {
                        s.id = n;
                    }
                }
            }
        }
        // Saved layouts name their scripts too.
        let layouts: Vec<(i64, String)> = self.store.layouts().iter().map(|l| (l.id, l.name.clone())).collect();
        for (lid, name) in layouts {
            let Ok(Some(json)) = self.store.layout_json(lid) else {
                continue;
            };
            let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&json) else {
                continue;
            };
            if rewrite_ids(&mut v, &id) {
                let _ = self.store.save_layout(lid, &name, &v.to_string());
            }
        }
        for file in self.script_files() {
            let Some(old) = moved_path(&file, to, from) else {
                continue;
            };
            let over = self.strategy_overrides(&old);
            if over.as_object().is_some_and(|o| !o.is_empty()) {
                self.set_strategy_overrides(&old, serde_json::json!({}));
                self.set_strategy_overrides(&file, over);
            }
            let style = self.strategy_mark_style(&old);
            if style != Default::default() {
                self.set_strategy_mark_style(&file, style);
                self.set_strategy_mark_style(&old, Default::default());
            }
        }
    }

    fn start_script(&mut self, file: &str, restore: Option<SavedStudy>) -> bool {
        let Some(lang) = Lang::of(file) else { return false };
        // Saved layouts name their scripts, and layouts can come from a file.
        if !opentern_core::transfer::stays_inside(file) {
            crate::diag::crumb("a saved script path leaves the scripts folder: not started");
            return false;
        }
        let confirm = lang == Lang::Pine && restore.is_none();
        self.scripts.push(ScriptRun {
            lang,
            file: file.to_string(),
            uid: None,
            restore,
            error: None,
            log: String::new(),
            kind: String::new(),
            props: serde_json::Value::Null,
            pine: None,
            compile_error: None,
            mtime: None,
            env_key: String::new(),
            checked: None,
        });
        let i = self.scripts.len() - 1;
        self.compile_on_chart(i, confirm)
    }

    /// Starts the scripts of a freshly loaded layout, and forgets scripts
    /// whose study was removed from the chart.
    pub(crate) fn sync_scripts(&mut self) {
        let pending = std::mem::take(&mut self.chart.pending_scripts);
        for s in pending {
            let file = s.id.split_once(':').map(|(_, f)| f.to_string()).unwrap_or_default();
            self.start_script(&file, Some(s));
        }
        let uids: Vec<u64> = self.chart.studies.iter().map(|s| s.uid).collect();
        self.scripts.retain(|r| r.uid.is_none_or(|u| uids.contains(&u)));
    }

    /// Picks up script file changes. Called every frame.
    pub(crate) fn poll_scripts(&mut self) {
        self.sync_scripts();
        self.request_feeds();
        self.publish_script_errors();
        for i in 0..self.scripts.len() {
            self.poll_pine(i);
        }
    }

    /// Script errors, by chart study, for the legend.
    pub(crate) fn publish_script_errors(&mut self) {
        self.chart.study_errors = self
            .scripts
            .iter()
            .filter_map(|r| Some((r.uid?, r.error.clone()?)))
            .collect();
    }
}

/// Builds a non-Pine strategy for another symbol (portfolio runs).
pub(crate) fn other_builder(
    lang: Lang,
    src: String,
    file: String,
    over: serde_json::Value,
) -> Option<crate::lab::Build> {
    match lang {
        Lang::Pine => None,
        _ => {
            let host = crate::pine_host::inproc_lang(lang);
            Some(std::sync::Arc::new(
                move |s: &opentern_core::Symbol, extra: &serde_json::Value| {
                    let c =
                        opentern_script::inproc::compile(host.clone(), &src, &file, crate::pine_host::syminfo_of(s))
                            .map_err(|e| e.to_string())?;
                    let c = c.with_props(&opentern_engine::merge_json(&over, extra));
                    Ok((c.meta(), c.factory()))
                },
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours() {
        assert_eq!(parse_color("#2962FF"), Rgba::hex(0x2962FF));
        assert_eq!(parse_color("#11223344"), Rgba(0x11223344));
        assert_eq!(parse_color("red"), Rgba::hex(0xF23645));
    }

    #[test]
    fn a_python_file_is_not_a_script() {
        assert_eq!(Lang::of("ideas/evil.py"), None);
        assert_eq!(Lang::of("ideas/rsi.pine"), Some(Lang::Pine));
    }
}
