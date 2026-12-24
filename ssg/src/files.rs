//! The few things that the generator does with files. Paths are text with `/` between their parts.

use std::fs;

/// Joins a folder and a name.
pub fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        return String::from(name);
    }
    if folder.ends_with('/') {
        return format!("{folder}{name}");
    }
    format!("{folder}/{name}")
}

/// The folder that holds a path, or nothing for a bare name.
pub fn parent(path: &str) -> String {
    match path.rfind('/') {
        Some(at) => String::from(&path[..at]),
        None => String::new(),
    }
}

/// Whether a path, as the site's own files name each other, stays inside its folder: it is relative,
/// and no part of it is empty, `.` or `..`, or has a character that a URL or a shell would trip over.
pub fn is_plain(path: &str) -> bool {
    if path.is_empty() || path.starts_with('/') {
        return false;
    }
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return false;
        }
        let bytes = part.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let c = bytes[i];
            let fine = (c >= b'a' && c <= b'z') || (c >= b'A' && c <= b'Z') || (c >= b'0' && c <= b'9') || c == b'.' || c == b'-' || c == b'_';
            if !fine {
                return false;
            }
            i += 1;
        }
    }
    true
}

pub fn read(path: &str) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) => Err(format!("can't read {path}: {error}")),
    }
}

/// Reads a file that may not exist.
pub fn read_optional(path: &str) -> Result<Option<String>, String> {
    if !is_file(path) {
        return Ok(None);
    }
    match read(path) {
        Ok(text) => Ok(Some(text)),
        Err(why) => Err(why),
    }
}

/// Writes a file, and first makes the folders that it is in.
pub fn write(path: &str, contents: &str) -> Result<(), String> {
    let folder = parent(path);
    if !folder.is_empty() {
        if let Err(error) = fs::create_dir_all(folder.as_str()) {
            return Err(format!("can't make the folder {folder}: {error}"));
        }
    }
    match fs::write(path, contents) {
        Ok(()) => Ok(()),
        Err(error) => Err(format!("can't write {path}: {error}")),
    }
}

pub fn read_bytes(path: &str) -> Result<Vec<u8>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(error) => Err(format!("can't read {path}: {error}")),
    }
}

/// Writes bytes to a file, and first makes the folders that it is in.
pub fn write_bytes(path: &str, contents: &[u8]) -> Result<(), String> {
    let folder = parent(path);
    if !folder.is_empty() {
        if let Err(error) = fs::create_dir_all(folder.as_str()) {
            return Err(format!("can't make the folder {folder}: {error}"));
        }
    }
    match fs::write(path, contents) {
        Ok(()) => Ok(()),
        Err(error) => Err(format!("can't write {path}: {error}")),
    }
}

/// Removes a folder and all that is in it.
pub fn remove_all(path: &str) -> Result<(), String> {
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(error) => Err(format!("can't remove {path}: {error}")),
    }
}

pub fn is_file(path: &str) -> bool {
    match fs::metadata(path) {
        Ok(metadata) => metadata.is_file(),
        Err(_) => false,
    }
}

pub fn is_dir(path: &str) -> bool {
    match fs::metadata(path) {
        Ok(metadata) => metadata.is_dir(),
        Err(_) => false,
    }
}

fn walk(root: &str, below: &str, found: &mut Vec<String>) -> Result<(), String> {
    let folder = if below.is_empty() { String::from(root) } else { join(root, below) };
    let entries = match fs::read_dir(folder.as_str()) {
        Ok(entries) => entries,
        Err(error) => return Err(format!("can't list {folder}: {error}")),
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => return Err(format!("can't list {folder}: {error}")),
        };
        let name = match entry.file_name().into_string() {
            Ok(name) => name,
            Err(_) => return Err(format!("a name in {folder} isn't UTF-8")),
        };
        let path = join(below, &name);
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(error) => return Err(format!("can't tell what {path} is: {error}")),
        };
        if kind.is_dir() {
            if let Err(why) = walk(root, &path, found) {
                return Err(why);
            }
        } else if kind.is_file() {
            found.push(path);
        } else {
            return Err(format!("{path} is neither a file nor a folder, and links aren't followed"));
        }
    }
    Ok(())
}

/// Every file below `root`, as paths from it, in the order of their bytes. A missing folder has none.
pub fn list(root: &str) -> Result<Vec<String>, String> {
    let mut found: Vec<String> = Vec::new();
    if !is_dir(root) {
        return Ok(found);
    }
    if let Err(why) = walk(root, "", &mut found) {
        return Err(why);
    }
    sort(&mut found);
    Ok(found)
}

/// Every file below one of the site's folders, without what the file managers of Windows and of a Mac leave in
/// each folder that they show.
pub fn list_sources(root: &str) -> Result<Vec<String>, String> {
    let mut found: Vec<String> = Vec::new();
    for path in list(root)? {
        let name = match path.rsplit_once('/') {
            Some((_, name)) => name,
            None => path.as_str(),
        };
        if name != ".DS_Store" && !name.starts_with("._") && name != "Thumbs.db" && name != "desktop.ini" {
            found.push(path);
        }
    }
    Ok(found)
}

/// Sorts text by its bytes. It is an insertion sort, which is quick enough for a site's few thousand names
/// and is the same on every build.
pub fn sort(items: &mut Vec<String>) {
    let mut i = 1;
    while i < items.len() {
        let mut j = i;
        while j > 0 && items[j - 1].as_bytes() > items[j].as_bytes() {
            items.swap(j - 1, j);
            j -= 1;
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert_eq!(join("a/b", "c.md"), "a/b/c.md");
        assert_eq!(join("a/", "c.md"), "a/c.md");
        assert_eq!(join("", "c.md"), "c.md");
        assert_eq!(parent("a/b/c.md"), "a/b");
        assert_eq!(parent("c.md"), "");
        assert!(is_plain("answers/read-a-file.md"));
        assert!(is_plain("a_b/C-1.txt"));
        assert!(!is_plain("../secret"));
        assert!(!is_plain("a/../b"));
        assert!(!is_plain("/etc/passwd"));
        assert!(!is_plain("a//b"));
        assert!(!is_plain("a/./b"));
        assert!(!is_plain("a b"));
        assert!(!is_plain("a\\b"));
        assert!(!is_plain(""));
    }

    #[test]
    fn sorts_by_bytes() {
        let mut names = vec![String::from("b"), String::from("a/z"), String::from("B"), String::from("a"), String::from("a/b")];
        sort(&mut names);
        assert_eq!(names, vec![String::from("B"), String::from("a"), String::from("a/b"), String::from("a/z"), String::from("b")]);
    }

    #[test]
    fn writes_lists_and_reads() {
        let root = format!("{}/ssg-files-test-{}", std::env::temp_dir().display(), std::process::id());
        write(&join(&root, "b/two.txt"), "2").unwrap();
        write(&join(&root, "a.txt"), "1").unwrap();
        write(&join(&root, "b/c/three.txt"), "3").unwrap();
        assert_eq!(list(&root).unwrap(), vec![String::from("a.txt"), String::from("b/c/three.txt"), String::from("b/two.txt")]);
        assert_eq!(read(&join(&root, "b/c/three.txt")).unwrap(), "3");
        assert!(is_file(&join(&root, "a.txt")));
        assert!(is_dir(&join(&root, "b")));
        assert!(!is_file(&join(&root, "missing")));
        assert_eq!(read_optional(&join(&root, "missing")).unwrap(), None);
        assert!(read(&join(&root, "missing")).unwrap_err().contains("missing"));
        assert!(list(&join(&root, "nowhere")).unwrap().is_empty());
        for name in [".DS_Store", "b/._two.txt", "b/Thumbs.db", "b/c/desktop.ini"] {
            write(&join(&root, name), "a file manager's own").unwrap();
        }
        assert_eq!((list(&root).unwrap().len(), list_sources(&root).unwrap().len()), (7, 3));
        write_bytes(&join(&root, "d/bytes.bin"), &[0, 159, 255]).unwrap();
        assert_eq!(read_bytes(&join(&root, "d/bytes.bin")).unwrap(), vec![0, 159, 255]);
        remove_all(&root).unwrap();
        assert!(!is_dir(&root));
    }
}
