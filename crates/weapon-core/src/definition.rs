//! What a capability is defined by, as hashes, and how a file is read for it.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

/// The largest file that is read for its text. A larger one gives no definition, and it says so.
pub const MOST_BYTES: u64 = 4 << 20;
/// The largest library of a native plugin that is hashed.
pub const MOST_LIBRARY: u64 = 256 << 20;

/// The SHA-256 of some bytes, in hexadecimal digits.
pub fn hash(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Whether this is written as [`hash`] writes one.
pub fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The hash of some parts together.
fn sealed(parts: &BTreeMap<String, String>) -> String {
    let lines: String = parts.iter().map(|(n, h)| format!("{n} {h}\n")).collect();
    hash(lines)
}

/// What a capability is made of when it was read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Definition {
    /// The hash of the one file it is, or of the lines `name hash` of its parts, in their order.
    pub sha256: String,
    /// The hash of each part, by the name that a comparison shows.
    pub parts: BTreeMap<String, String>,
    /// What belongs to it and was not read.
    pub unread: Vec<String>,
    /// The other recipes of the file that it leads to.
    pub leads: Vec<String>,
}

impl Definition {
    /// A capability that is one file.
    pub fn file(bytes: &[u8]) -> Self {
        let sha256 = hash(bytes);
        let parts = BTreeMap::from([("text".to_string(), sha256.clone())]);
        Self {
            sha256,
            parts,
            ..Self::default()
        }
    }

    /// A capability of more parts, each given by its name and its bytes. An empty part is left out.
    pub fn of<B: AsRef<[u8]>>(parts: impl IntoIterator<Item = (&'static str, B)>) -> Self {
        let parts = parts.into_iter().filter(|(_, b)| !b.as_ref().is_empty());
        let parts: BTreeMap<_, _> = parts.map(|(name, b)| (name.into(), hash(b))).collect();
        Self {
            sha256: sealed(&parts),
            parts,
            ..Self::default()
        }
    }

    /// The same with one more part, given by its hash.
    pub fn with(mut self, name: &str, hash: &str) -> Self {
        self.parts.insert(name.into(), hash.into());
        self.sha256 = sealed(&self.parts);
        self
    }
}

/// The bytes of a plain file of at most `most` bytes. A pipe or a device could give no end.
pub fn bytes_of(path: &Path, most: u64) -> Result<Vec<u8>, String> {
    let read = || -> std::io::Result<Option<Vec<u8>>> {
        if !path.metadata()?.is_file() {
            return Ok(None);
        }
        let (mut bytes, file) = (Vec::new(), std::fs::File::open(path)?);
        file.take(most + 1).read_to_end(&mut bytes)?;
        Ok((bytes.len() as u64 <= most).then_some(bytes))
    };
    // The kind of the error alone, because the path would tie a definition to its folder.
    let read = read().map_err(|e| e.kind().to_string())?;
    read.ok_or_else(|| format!("is no plain file of at most {} MiB", most >> 20))
}

/// The text of a file, for [`MOST_BYTES`].
pub fn text_of(path: &Path) -> Result<String, String> {
    String::from_utf8(bytes_of(path, MOST_BYTES)?).map_err(|_| "is not UTF-8".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hash_is_the_one_every_tool_tells() {
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(hash(""), empty);
        assert!(is_hash(empty));
        for wrong in ["", "e3b0", &empty.to_uppercase(), &empty.replace('e', "g")] {
            assert!(!is_hash(wrong), "{wrong}");
        }
        let one = Definition::file(b"x");
        assert_eq!((&one.sha256, &one.parts["text"]), (&hash("x"), &hash("x")));
    }

    #[test]
    fn every_part_counts_and_an_empty_one_is_left_out() {
        let all = Definition::of([("b", "2"), ("a", "1"), ("c", "")]);
        assert_eq!(all, Definition::of([("a", "1"), ("b", "2")]));
        assert_eq!(all, Definition::of([("a", "1")]).with("b", &hash("2")));
        assert_eq!(
            all.sha256,
            hash(format!("a {}\nb {}\n", hash("1"), hash("2")))
        );
        assert_ne!(all.sha256, Definition::of([("a", "2"), ("b", "1")]).sha256);
        assert_ne!(all.sha256, Definition::of([("a", "1"), ("c", "2")]).sha256);
    }

    #[test]
    fn a_file_is_read_whole_or_not_at_all() {
        let file = std::env::temp_dir().join(format!("weapon-bytes-{}", std::process::id()));
        std::fs::write(&file, [b'x', 0xff, b'y']).unwrap();
        assert_eq!(bytes_of(&file, 3).unwrap().len(), 3);
        assert!(bytes_of(&file, 2).unwrap_err().contains("no plain file"));
        assert_eq!(text_of(&file).unwrap_err(), "is not UTF-8");
        std::fs::remove_file(&file).unwrap();
        assert_eq!(text_of(&file).unwrap_err(), "entity not found");
        let folder = bytes_of(&std::env::temp_dir(), 9).unwrap_err();
        assert!(folder.contains("no plain file"));
    }
}
