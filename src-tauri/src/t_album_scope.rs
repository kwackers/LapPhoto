//! Folder selection shared by disk traversal, preview counts and catalogue queries.
use serde::{Deserialize, Serialize};
use std::path::{Component, Path};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct FolderRule {
    /// Slash-separated path relative to the album; empty means the album root.
    pub path: String,
    pub included: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderSelection {
    pub rules: Vec<FolderRule>,
}

pub fn validate_relative_path(path: &str) -> Result<(), String> {
    if path.is_empty() { return Ok(()); }
    if path.contains(['\\', '\0', ':'])
        || path.split('/').any(|part| part.is_empty() || part == "." || part == "..")
        || Path::new(path).components().any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err("Folder selections must be relative paths inside the album".into());
    }
    Ok(())
}

fn within(path: &str, ancestor: &str) -> bool {
    ancestor.is_empty() || path == ancestor
        || path.strip_prefix(ancestor).is_some_and(|rest| rest.starts_with('/'))
}

impl FolderSelection {
    pub fn new(rules: &[FolderRule]) -> Result<Self, String> {
        let mut sorted = rules.to_vec();
        for rule in &sorted { validate_relative_path(&rule.path)?; }
        sorted.sort_by(|a, b| a.path.cmp(&b.path));
        if sorted.windows(2).any(|pair| pair[0].path == pair[1].path) {
            return Err("A folder has more than one selection rule".into());
        }
        let mut selection = Self { rules: vec![FolderRule { path: String::new(), included: true }] };
        for rule in sorted {
            if rule.path.is_empty() { selection.rules[0] = rule; }
            else if selection.includes_relative(&rule.path) != rule.included { selection.rules.push(rule); }
        }
        Ok(selection)
    }

    pub fn from_saved(rules: &[FolderRule], excluded: &[String]) -> Self {
        if !rules.is_empty() {
            // Invalid saved rules must never broaden a deliberately restricted album.
            return Self::new(rules).unwrap_or_else(|_| Self {
                rules: vec![FolderRule { path: String::new(), included: false }],
            });
        }
        let legacy = excluded.iter().map(|path| FolderRule { path: path.clone(), included: false }).collect::<Vec<_>>();
        Self::new(&legacy).unwrap_or_else(|_| Self {
            rules: vec![FolderRule { path: String::new(), included: false }],
        })
    }

    pub fn includes_relative(&self, path: &str) -> bool {
        self.rules.iter().filter(|rule| within(path, &rule.path))
            .max_by_key(|rule| rule.path.len()).map(|rule| rule.included).unwrap_or(true)
    }

    pub fn relative(root: &Path, path: &Path) -> Option<String> {
        let relative = path.strip_prefix(root).ok()?;
        Some(relative.components().map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>().join("/"))
    }

    pub fn includes_folder(&self, root: &Path, path: &Path) -> bool {
        Self::relative(root, path).is_some_and(|relative| self.includes_relative(&relative))
    }

    pub fn includes_file(&self, root: &Path, path: &Path) -> bool {
        path.parent().is_some_and(|parent| self.includes_folder(root, parent))
    }

    /// A missing parent may contain retained, unselected descendants. Never
    /// remove that whole subtree through a cascading folder deletion.
    pub fn subtree_fully_included(&self, root: &Path, path: &Path) -> bool {
        let Some(relative) = Self::relative(root, path) else { return false; };
        self.includes_relative(&relative)
            && !self.rules.iter().any(|rule| !rule.included && rule.path != relative && within(&rule.path, &relative))
    }

    /// Traverse scaffolding ancestors of selected folders, without indexing their files.
    pub fn can_traverse(&self, root: &Path, path: &Path) -> bool {
        let Some(relative) = Self::relative(root, path) else { return false; };
        relative.is_empty() || self.includes_relative(&relative)
            || self.rules.iter().any(|rule| rule.included && within(&rule.path, &relative))
    }
}

/// Evaluate the most specific folder rule. Legacy exclusions still work before
/// an album's first edit with the nested picker. Use exact component boundaries,
/// never SQL LIKE: folder names may contain %, _, quotes and non-ASCII text.
pub fn excluded_sql(folder: &str, album: &str) -> String {
    let base = format!("rtrim(replace({album}.path, char(92), '/'), '/')");
    let full = format!("rtrim(replace({folder}.path, char(92), '/'), '/')");
    let relative = format!("CASE WHEN {full}={base} THEN '' ELSE substr({full},length({base})+2) END");
    let rule_path = "json_extract(rule.value,'$.path')";
    format!("CASE WHEN {album}.folder_rules != '[]' THEN
        COALESCE((SELECT json_extract(rule.value,'$.included') FROM json_each({album}.folder_rules) rule
            WHERE {rule_path}='' OR ({relative})={rule_path}
                OR substr(({relative}),1,length({rule_path})+1)={rule_path} || '/'
            ORDER BY length({rule_path}) DESC LIMIT 1),1)=0
        ELSE EXISTS (SELECT 1 FROM json_each({album}.excluded_folders) excluded
            WHERE {full}={base} || '/' || excluded.value
                OR substr({full},1,length({base} || '/' || excluded.value || '/'))
                    ={base} || '/' || excluded.value || '/') END")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rule(path: &str, included: bool) -> FolderRule { FolderRule { path: path.into(), included } }

    #[test]
    fn selecting_two_trips_does_not_include_their_parent_files_or_neighbours() {
        let selection = FolderSelection::new(&[rule("", false), rule("Holidays/Romania", true), rule("Family/2025", true)]).unwrap();
        let root = Path::new("/photos");
        for folder in ["/photos", "/photos/Holidays", "/photos/Family"] {
            assert!(selection.can_traverse(root, Path::new(folder)));
            assert!(!selection.includes_file(root, &Path::new(folder).join("image.jpg")));
        }
        assert!(selection.includes_file(root, Path::new("/photos/Holidays/Romania/day1/image.jpg")));
        for folder in ["/photos/Holidays/Romania-old", "/photos/Holidays/Another trip", "/photos/New folder", "/other"] {
            assert!(!selection.can_traverse(root, Path::new(folder)));
            assert!(!selection.includes_file(root, &Path::new(folder).join("image.jpg")));
        }
    }

    #[test]
    fn deeper_overrides_and_legacy_exclusions_preserve_component_boundaries() {
        let selection = FolderSelection::new(&[rule("Holidays", false), rule("Holidays/客户_%", true), rule("Holidays/客户_%/Private", false)]).unwrap();
        assert!(!selection.includes_relative("Holidays"));
        assert!(selection.includes_relative("Holidays/客户_%/day1"));
        assert!(!selection.includes_relative("Holidays/客户_%/Private"));
        assert!(selection.includes_relative("Holidays-old"));
        let legacy = FolderSelection::from_saved(&[], &["Exports".into()]);
        assert!(!legacy.includes_relative("Exports/nested"));
        assert!(legacy.includes_relative("Other/Exports"));
        assert!(legacy.includes_relative("Exports-old"));
        assert!(!selection.subtree_fully_included(Path::new("/photos"), Path::new("/photos")));
        assert!(!selection.subtree_fully_included(Path::new("/photos"), Path::new("/photos/Holidays/客户_%")));
        assert!(selection.subtree_fully_included(Path::new("/photos"), Path::new("/photos/Holidays/客户_%/day1")));
    }

    #[test]
    fn invalid_or_duplicate_paths_cannot_escape_the_album() {
        for path in ["/absolute", "../sibling", "a/../b", "a//b", "a/", "a\\b", "C:/photos", "./a", "a\0b"] {
            assert!(FolderSelection::new(&[rule(path, true)]).is_err(), "{path}");
        }
        assert!(FolderSelection::new(&[rule("a", false), rule("a", true)]).is_err());
        let compact = FolderSelection::new(&[rule("a/b", true), rule("a", true)]).unwrap();
        assert_eq!(compact.rules, vec![rule("", true)]);
    }
}
