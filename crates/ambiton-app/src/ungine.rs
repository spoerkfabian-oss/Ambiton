//! Finds out where a folder lies in a project of the Ungine game engine:
//! `<project>/<name>.ungineproj` next to `<project>/Content/`.

use crate::export::file_name;
use std::path::Path;

const LONGEST_NAME: usize = 64;

/// The folder as seen from the project, such as `Content/Sounds/Footsteps`.
/// `None` if it is not inside the content of a project.
pub fn content_path(folder: &Path) -> Option<String> {
    // A link from elsewhere may lead into a project.
    direct_path(folder).or_else(|| direct_path(&folder.canonicalize().ok()?))
}

fn direct_path(folder: &Path) -> Option<String> {
    let project = folder
        .ancestors()
        .filter(|path| path.file_name().is_some_and(|name| name == "Content"))
        .filter_map(Path::parent)
        .find(|parent| holds_project(parent))?;
    let parts = folder.strip_prefix(project).ok()?.components();
    let parts: Vec<_> = parts
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    folder.is_dir().then(|| parts.join("/"))
}

fn holds_project(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|entry| entry.path().extension().is_some_and(|e| e == "ungineproj"))
    })
}

/// The file name for a cue the user called `text`, or `None` if it cannot be used.
pub fn cue_name(text: &str) -> Option<String> {
    // Without any letter or digit nothing would be left of the name.
    let usable = text.chars().any(|c| c.is_ascii_alphanumeric());
    let name = usable.then(|| file_name(text))?;
    let device = matches!(name.as_str(), "con" | "prn" | "aux" | "nul")
        || ["com", "lpt"].iter().any(|port| {
            name.strip_prefix(port)
                .is_some_and(|n| n.len() == 1 && n != "0" && n.parse::<u8>().is_ok())
        });
    (name.len() <= LONGEST_NAME && !device).then_some(name)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::path::PathBuf;

    /// An empty project. Returns its root and a sound folder in it.
    pub fn project(name: &str) -> (PathBuf, PathBuf) {
        let id = std::process::id();
        let root = std::env::temp_dir().join(format!("ambiton-ungine-{name}-{id}"));
        let _ = std::fs::remove_dir_all(&root);
        let sounds = root.join("Content/Sounds/Footsteps");
        std::fs::create_dir_all(&sounds).unwrap();
        std::fs::write(root.join("Game.ungineproj"), "{}").unwrap();
        (root, sounds)
    }

    #[test]
    fn only_folders_in_the_content_of_a_project_count() {
        let (root, sounds) = project("folders");
        let path = |folder: &Path| content_path(folder);
        assert_eq!(path(&sounds).as_deref(), Some("Content/Sounds/Footsteps"));
        assert_eq!(path(&root.join("Content")).as_deref(), Some("Content"));
        assert_eq!(path(&root), None);
        assert_eq!(path(&root.join("Content/Gone")), None);
        // A folder of that name further down does not hide the real one.
        let nested = sounds.join("Content");
        std::fs::create_dir(&nested).unwrap();
        assert_eq!(
            path(&nested).as_deref(),
            Some("Content/Sounds/Footsteps/Content")
        );
        #[cfg(unix)]
        {
            let link = root.join("link");
            std::os::unix::fs::symlink(&sounds, &link).unwrap();
            assert_eq!(path(&link).as_deref(), Some("Content/Sounds/Footsteps"));
        }
        std::fs::remove_file(root.join("Game.ungineproj")).unwrap();
        assert_eq!(path(&sounds), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn names_work_on_windows_too() {
        assert_eq!(
            cue_name(" Footsteps Gravel ").as_deref(),
            Some("footsteps_gravel")
        );
        assert_eq!(cue_name("Tür").as_deref(), Some("t_r"));
        assert_eq!(cue_name("com10").as_deref(), Some("com10"));
        assert_eq!(cue_name(&"a".repeat(64)), Some("a".repeat(64)));
        for bad in ["", "  ", "???", "CON", "nul", "com1", &"a".repeat(65)] {
            assert_eq!(cue_name(bad), None, "{bad}");
        }
    }
}
