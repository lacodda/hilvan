//! The prompts material is compiled with, versioned in the repository.
//!
//! A template is a file under `prompts/<name>/<version>.toml`: the system
//! prompt, the prompt with the learner model's placeholders, and the prompt
//! that asks again after a refusal. A released version is never edited - a
//! change is the next file - so a material that says it was made with
//! `story` 1 was made with exactly the words in `prompts/story/1.toml`. A
//! test holds every released file to its fingerprint.
//!
//! Placeholders are `{name}`, filled in one pass: what is put in is never
//! read again for placeholders, so a story quoted back in a retry may hold
//! braces of its own.

use std::collections::HashMap;

use anyhow::{Result, bail};
use serde::Deserialize;

/// One version of a template, as the binary carries it.
#[derive(Debug, Clone, Copy)]
pub struct Template {
    pub name: &'static str,
    pub version: u32,
    /// The file, as written.
    pub text: &'static str,
}

/// Every version of every template, oldest first. A material asked for is
/// made with the newest version of its template; the older ones stay, so a
/// request asked for before an upgrade is written with the version it was
/// asked with.
pub const TEMPLATES: &[Template] = &[Template {
    name: "story",
    version: 1,
    text: include_str!("../../prompts/story/1.toml"),
}];

/// A template's three prompts.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prompts {
    pub system: String,
    pub prompt: String,
    pub retry: String,
}

impl Template {
    /// The newest version of a template, or `None` for no template of that
    /// name.
    #[must_use]
    pub fn newest(name: &str) -> Option<Self> {
        TEMPLATES
            .iter()
            .filter(|template| template.name == name)
            .max_by_key(|template| template.version)
            .copied()
    }

    /// A version of a template, or `None` when the binary has no such one.
    #[must_use]
    pub fn of(name: &str, version: u32) -> Option<Self> {
        TEMPLATES.iter().find(|template| template.name == name && template.version == version).copied()
    }

    /// Its prompts.
    ///
    /// # Errors
    ///
    /// Fails on a file that is not the three prompts; a test reads every
    /// template, so a release never carries one.
    pub fn prompts(&self) -> Result<Prompts> {
        toml::from_str(self.text).map_err(|error| anyhow::anyhow!("prompts/{}/{}.toml is malformed: {error}", self.name, self.version))
    }
}

/// Fills a prompt's placeholders, in one pass.
///
/// # Errors
///
/// Fails on a placeholder `values` does not have: a template that asks for
/// something the code does not give is a mistake to see, not a hole to send.
pub fn fill<S: std::hash::BuildHasher>(text: &str, values: &HashMap<&str, String, S>) -> Result<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            bail!("a brace is never closed: {:?}", &rest[open..rest.len().min(open + 40)]);
        };
        let name = &after[..close];
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            bail!("{{{name}}} is not a placeholder");
        }
        let Some(value) = values.get(name) else {
            bail!("the template asks for {{{name}}}, which nothing fills");
        };
        out.push_str(value);
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::path::PathBuf;

    use sha2::{Digest, Sha256};

    use super::*;

    /// The fingerprints of the released versions. A version is released
    /// with the tag that first carries it, and from then on a material made
    /// with it has to be reproducible from the file: a change to the file is
    /// a new version, never an edit.
    const RELEASED: &[(&str, u32, &str)] = &[("story", 1, "065edd2420d0dd09d193cc2729a74b800313b218f8879e209937f9fb2eafd024")];

    fn fingerprint(text: &str) -> String {
        // Line endings as checked out are not the template's words: a
        // Windows checkout must agree with a Linux one.
        let digest = Sha256::digest(text.replace("\r\n", "\n").as_bytes());
        digest.iter().fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
    }

    #[test]
    fn every_template_reads() {
        for template in TEMPLATES {
            let prompts = template.prompts().unwrap();
            assert!(!prompts.system.trim().is_empty() && !prompts.prompt.trim().is_empty() && !prompts.retry.trim().is_empty());
            assert!(prompts.retry.contains("{prompt}"), "a retry has to carry the prompt it retries");
        }
    }

    #[test]
    fn every_file_is_a_registered_template_and_every_template_a_file() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("prompts");
        let mut files = Vec::new();
        for name in std::fs::read_dir(&root).unwrap() {
            let name = name.unwrap();
            for version in std::fs::read_dir(name.path()).unwrap() {
                let version = version.unwrap().path();
                let number: u32 = version.file_stem().unwrap().to_str().unwrap().parse().unwrap();
                files.push((name.file_name().into_string().unwrap(), number, std::fs::read_to_string(&version).unwrap()));
            }
        }
        assert_eq!(
            files.len(),
            TEMPLATES.len(),
            "a file under prompts/ is not in TEMPLATES, or the other way round"
        );
        for (name, version, text) in files {
            let template = Template::of(&name, version).unwrap_or_else(|| panic!("prompts/{name}/{version}.toml is not in TEMPLATES"));
            assert_eq!(template.text.replace("\r\n", "\n"), text.replace("\r\n", "\n"));
        }
    }

    #[test]
    fn a_released_template_is_never_edited() {
        for (name, version, expected) in RELEASED {
            let template = Template::of(name, *version).unwrap_or_else(|| panic!("{name} {version} was released and has to stay"));
            assert_eq!(
                fingerprint(template.text),
                *expected,
                "prompts/{name}/{version}.toml was released and is never edited: write the change as the next version"
            );
        }
    }

    #[test]
    fn the_newest_version_is_the_one_asked_for() {
        assert_eq!(
            Template::newest("story").map(|template| template.version),
            TEMPLATES.iter().filter(|t| t.name == "story").map(|t| t.version).max()
        );
        assert!(Template::newest("sonnet").is_none());
    }

    #[test]
    fn placeholders_are_filled_once() {
        let values = HashMap::from([("name", "{name}".to_string()), ("count", "3".to_string())]);
        assert_eq!(fill("{name} has {count}.", &values).unwrap(), "{name} has 3.");
        assert!(fill("{missing}", &values).unwrap_err().to_string().contains("missing"));
        assert!(fill("an { open brace", &values).is_err());
        assert!(fill("{Not A Name}", &values).is_err());
    }
}
