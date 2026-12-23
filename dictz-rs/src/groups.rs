//! Dictionary groups (0.4.3): named sets of dictionaries, one of them active.
//!
//! Same file and rules as the Python edition (`dictz/core/groups.py`):
//! `groups.json` in the data folder, dictionaries by their id in
//! `dictionaries.json`; `active` "" = every dictionary is searched.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

/// File name inside the data folder.
pub const GROUPS_FILE: &str = "groups.json";

/// One group.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Group {
    /// Its name.
    pub name: String,
    /// Ids of its dictionaries.
    pub dictionaries: Vec<String>,
}

/// The groups file.
#[derive(Debug, Clone, Default)]
pub struct Groups {
    path: Option<PathBuf>,
    /// Name of the group searched now ("" = every dictionary).
    pub active: String,
    /// The groups in order.
    pub items: Vec<Group>,
}

fn unique(ids: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for i in ids {
        if !out.contains(i) {
            out.push(i.clone());
        }
    }
    out
}

impl Groups {
    /// Read `data_dir/groups.json` (`None` = in memory only).
    pub fn open(data_dir: Option<&Path>) -> Self {
        let mut g = Self {
            path: data_dir.map(|d| d.join(GROUPS_FILE)),
            ..Default::default()
        };
        g.reload();
        g
    }

    /// Read the file again.
    pub fn reload(&mut self) {
        self.active.clear();
        self.items.clear();
        let Some(data) = self
            .path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            return;
        };
        for g in data["groups"].as_array().into_iter().flatten() {
            let name = g["name"].as_str().unwrap_or("").trim().to_string();
            if name.is_empty() || self.get(&name).is_some() {
                continue;
            }
            let ids: Vec<String> = g["dictionaries"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|i| i.as_str().map(str::to_string))
                .collect();
            self.items.push(Group {
                name,
                dictionaries: unique(&ids),
            });
        }
        let active = data["active"].as_str().unwrap_or("").to_string();
        if self.get(&active).is_some() {
            self.active = active;
        }
    }

    /// The file's text, byte for byte what the Python edition writes.
    pub fn to_text(&self) -> String {
        let doc = json!({"version": 1, "active": self.active, "groups": self.items.iter()
            .map(|g| json!({"name": g.name, "dictionaries": g.dictionaries})).collect::<Vec<_>>()});
        pretty_json(&doc)
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = path.with_file_name(format!(".{GROUPS_FILE}.{}.tmp", std::process::id()));
        if std::fs::write(&tmp, self.to_text()).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }

    /// Names in order.
    pub fn names(&self) -> Vec<String> {
        self.items.iter().map(|g| g.name.clone()).collect()
    }

    /// A group by its exact name.
    pub fn get(&self, name: &str) -> Option<&Group> {
        self.items.iter().find(|g| g.name == name)
    }

    /// Exact name, else the same without regard to case.
    pub fn find(&self, name: &str) -> Option<String> {
        if self.get(name).is_some() {
            return Some(name.to_string());
        }
        let low = name.to_lowercase();
        self.items
            .iter()
            .map(|g| &g.name)
            .find(|n| n.to_lowercase() == low)
            .cloned()
    }

    /// Ids of a group's dictionaries.
    pub fn ids(&self, name: &str) -> Vec<String> {
        self.get(name)
            .map(|g| g.dictionaries.clone())
            .unwrap_or_default()
    }

    /// Create the group or replace what is in it.
    pub fn set(&mut self, name: &str, ids: &[String]) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let ids = unique(ids);
        match self.items.iter_mut().find(|g| g.name == name) {
            Some(g) => g.dictionaries = ids,
            None => self.items.push(Group {
                name: name.to_string(),
                dictionaries: ids,
            }),
        }
        self.save();
    }

    /// Put more dictionaries into a group.
    pub fn add(&mut self, name: &str, ids: &[String]) {
        let mut all = self.ids(name);
        all.extend_from_slice(ids);
        self.set(name, &all);
    }

    /// Take dictionaries out of a group.
    pub fn drop_from(&mut self, name: &str, ids: &[String]) {
        if self.get(name).is_some() {
            let left: Vec<String> = self
                .ids(name)
                .into_iter()
                .filter(|i| !ids.contains(i))
                .collect();
            self.set(name, &left);
        }
    }

    /// A dictionary's file moved: its id changed.
    pub fn replace_id(&mut self, old: &str, new: &str) {
        let mut hit = false;
        for g in &mut self.items {
            if g.dictionaries.iter().any(|i| i == old) {
                let ids: Vec<String> = g
                    .dictionaries
                    .iter()
                    .map(|i| if i == old { new.to_string() } else { i.clone() })
                    .collect();
                g.dictionaries = unique(&ids);
                hit = true;
            }
        }
        if hit {
            self.save();
        }
    }

    /// `false` when `new` is empty or taken.
    pub fn rename(&mut self, name: &str, new: &str) -> bool {
        let new = new.trim();
        if self.get(name).is_none() || new.is_empty() || (new != name && self.get(new).is_some()) {
            return false;
        }
        if let Some(g) = self.items.iter_mut().find(|g| g.name == name) {
            g.name = new.to_string();
        }
        if self.active == name {
            self.active = new.to_string();
        }
        self.save();
        true
    }

    /// Delete a group (its dictionaries stay).
    pub fn delete(&mut self, name: &str) {
        self.items.retain(|g| g.name != name);
        if self.active == name {
            self.active.clear();
        }
        self.save();
    }

    /// Search this group from now on ("" = every dictionary).
    pub fn set_active(&mut self, name: &str) {
        self.active = if self.get(name).is_some() {
            name.to_string()
        } else {
            String::new()
        };
        self.save();
    }
}

/// JSON like Python's `json.dumps(…, ensure_ascii=False, indent=1)` + newline.
pub fn pretty_json(doc: &Value) -> String {
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    let _ = serde::Serialize::serialize(doc, &mut ser);
    buf.push(b'\n');
    String::from_utf8(buf).unwrap_or_default()
}
