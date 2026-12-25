//! Local slash-command bundles for loading several Plaesy skills at once.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct Bundle {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub instruction: String,
    pub skills: Vec<String>,
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn dir(skills: &Path) -> PathBuf {
    skills.join("skill-bundles")
}

fn path(skills: &Path, name: &str) -> Result<PathBuf, String> {
    if !valid_name(name) {
        return Err(format!("nama bundle tidak valid: {name}"));
    }
    Ok(dir(skills).join(format!("{name}.yaml")))
}

pub fn save(skills: &Path, bundle: &Bundle, overwrite: bool) -> Result<(), String> {
    if !valid_name(&bundle.name) {
        return Err(format!("nama bundle tidak valid: {}", bundle.name));
    }
    if bundle.skills.is_empty() {
        return Err("bundle harus memiliki minimal satu skill".into());
    }
    let mut unique = std::collections::BTreeSet::new();
    if bundle.skills.iter().any(|name| !unique.insert(name)) {
        return Err("skill bundle tidak boleh duplikat".into());
    }
    if bundle.skills.iter().any(|n| !valid_name(n)) {
        return Err("nama skill bundle tidak valid".into());
    }
    let target = path(skills, &bundle.name)?;
    if fs::symlink_metadata(&target).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err("bundle target tidak boleh berupa symlink".into());
    }
    if target.exists() && !overwrite {
        return Err(format!("bundle sudah ada: {}", bundle.name));
    }
    fs::create_dir_all(dir(skills)).map_err(|e| e.to_string())?;
    let text = serde_yaml::to_string(bundle).map_err(|e| e.to_string())?;
    let tmp = target.with_extension(format!("{}.{}.tmp", bundle.name, std::process::id()));
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &target).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

pub fn load(skills: &Path, name: &str) -> Result<Bundle, String> {
    let file = path(skills, name)?;
    if file.is_symlink() {
        return Err(format!("bundle tidak valid: {name}"));
    }
    let text = fs::read_to_string(&file).map_err(|_| format!("bundle tidak ditemukan: {name}"))?;
    let bundle: Bundle =
        serde_yaml::from_str(&text).map_err(|e| format!("bundle tidak valid: {e}"))?;
    if file.is_symlink() || !valid_bundle(&bundle, name) {
        return Err(format!("bundle tidak valid: {name}"));
    }
    Ok(bundle)
}

fn valid_bundle(bundle: &Bundle, name: &str) -> bool {
    if bundle.name != name || !valid_name(name) || bundle.skills.is_empty() {
        return false;
    }
    let mut unique = std::collections::BTreeSet::new();
    bundle
        .skills
        .iter()
        .all(|skill| valid_name(skill) && unique.insert(skill))
}

pub fn list(skills: &Path) -> Result<Vec<Bundle>, String> {
    let root = dir(skills);
    let mut result = Vec::new();
    let files = fs::read_dir(root).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            String::new()
        } else {
            e.to_string()
        }
    })?;
    for entry in files {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().map_err(|e| e.to_string())?.is_symlink() {
            continue;
        }
        if entry.path().extension().is_some_and(|ext| ext == "yaml") {
            let text = fs::read_to_string(entry.path()).map_err(|e| e.to_string())?;
            if let Ok(bundle) = serde_yaml::from_str::<Bundle>(&text) {
                if valid_bundle(&bundle, &bundle.name) {
                    result.push(bundle);
                }
            }
        }
    }
    result.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(result)
}

pub fn delete(skills: &Path, name: &str) -> Result<(), String> {
    let file = path(skills, name)?;
    if file.is_symlink() {
        return Err(format!("bundle tidak valid: {name}"));
    }
    fs::remove_file(file).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("bundle tidak ditemukan: {name}")
        } else {
            e.to_string()
        }
    })
}

pub fn invocation(skills: &Path, name: &str) -> Result<(String, Vec<String>), String> {
    let bundle = load(skills, name)?;
    let mut parts = Vec::new();
    if !bundle.instruction.trim().is_empty() {
        parts.push(bundle.instruction.trim().to_owned());
    }
    let mut loaded = Vec::new();
    for member in bundle.skills {
        if let Ok(text) = super::chat_roles::load_skill(skills, &member) {
            loaded.push(member);
            parts.push(text);
        }
    }
    if loaded.is_empty() {
        return Err(format!("bundle tidak memuat skill tersedia: {name}"));
    }
    Ok((parts.join("\n\n"), loaded))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_loads_lists_and_deletes_bundle() {
        let temp = tempfile::tempdir().unwrap();
        let bundle = Bundle {
            name: "review".into(),
            description: "Review work".into(),
            instruction: "Use all skills".into(),
            skills: vec!["code-review".into()],
        };
        save(temp.path(), &bundle, false).unwrap();
        assert_eq!(load(temp.path(), "review").unwrap(), bundle);
        assert_eq!(list(temp.path()).unwrap(), vec![bundle.clone()]);
        assert!(save(temp.path(), &bundle, false).is_err());
        let invalid = Bundle {
            skills: Vec::new(),
            ..bundle.clone()
        };
        assert!(save(temp.path(), &invalid, true).is_err());
        assert_eq!(load(temp.path(), "review").unwrap(), bundle);
        delete(temp.path(), "review").unwrap();
        assert!(load(temp.path(), "review").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlink_bundle_files() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let outside = temp.path().join("outside.yaml");
        fs::write(
            &outside,
            "name: review\ndescription: ''\ninstruction: ''\nskills:\n  - valid\n",
        )
        .unwrap();
        let root = temp.path().join("skills");
        fs::create_dir_all(dir(&root)).unwrap();
        symlink(&outside, path(&root, "review").unwrap()).unwrap();
        assert!(load(&root, "review").is_err());
        assert!(delete(&root, "review").is_err());
        assert_eq!(
            fs::read_to_string(outside).unwrap().lines().next(),
            Some("name: review")
        );
    }

    #[test]
    fn refuses_duplicate_members_on_save_and_load() {
        let temp = tempfile::tempdir().unwrap();
        let bundle = Bundle {
            name: "duplicate".into(),
            description: String::new(),
            instruction: String::new(),
            skills: vec!["review".into(), "review".into()],
        };
        assert!(save(temp.path(), &bundle, false).is_err());
        fs::create_dir_all(dir(temp.path())).unwrap();
        fs::write(
            path(temp.path(), "duplicate").unwrap(),
            "name: duplicate\ndescription: ''\ninstruction: ''\nskills:\n  - review\n  - review\n",
        )
        .unwrap();
        assert!(load(temp.path(), "duplicate").is_err());
        assert!(list(temp.path()).unwrap().is_empty());
    }

    #[test]
    fn invocation_loads_available_members_and_skips_missing() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("present")).unwrap();
        fs::write(temp.path().join("present/SKILL.md"), "payload").unwrap();
        save(
            temp.path(),
            &Bundle {
                name: "all".into(),
                description: String::new(),
                instruction: "Do it".into(),
                skills: vec!["present".into(), "missing".into()],
            },
            false,
        )
        .unwrap();
        let (text, loaded) = invocation(temp.path(), "all").unwrap();
        assert!(text.contains("Do it") && text.contains("payload"));
        assert_eq!(loaded, vec!["present"]);
    }
}
