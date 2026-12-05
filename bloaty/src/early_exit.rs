//! Handle early exit outputs from bloaty

use std::{ffi::OsStr, fmt::Display, str::FromStr};

use tap::TryConv;

use crate::executor::{CommandError, Executor};

impl crate::executor::Command {
    /// Get Bloaty's help message.
    pub fn help(&self) -> Result<Help, CommandError> {
        let out = self.run(&[OsStr::new("--help")])?;
        if !out.stderr.is_empty() {
            return Err(CommandError::NotEmpty(out.stderr));
        }
        Ok(Help { raw: out.stdout })
    }

    /// Gets Bloaty's version information as text.
    pub fn version(&self) -> Result<Version, CommandError> {
        let out = self.run(&[OsStr::new("--version")])?;
        if !out.stderr.is_empty() {
            return Err(CommandError::NotEmpty(out.stderr));
        }
        Ok(Version { raw: out.stdout })
    }

    /// Gets a list of what sources Bloaty supports as text.
    pub fn list_sources(&self) -> Result<ListSources, CommandError> {
        let out = self.run(&[OsStr::new("--list-sources")])?;
        if !out.stdout.is_empty() {
            return Err(CommandError::NotEmpty(out.stdout));
        }
        Ok(ListSources { raw: out.stderr })
    }
}

/// Bloaty's `--help` output.
#[derive(Debug, Clone)]
pub struct Help {
    raw: String,
}

impl Display for Help {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.raw)
    }
}

impl Help {
    /// The help text as Bloaty printed it.
    pub fn raw(&self) -> &str {
        &self.raw
    }
}

/// Bloaty's `--version` output.
#[derive(Debug, Clone)]
pub struct Version {
    raw: String,
}

impl Version {
    /// The version text as Bloaty printed it.
    pub fn raw(&self) -> &str {
        &self.raw
    }

    /// Parses the version text into its major and minor numbers.
    pub fn parse(&self) -> Result<ParsedVersion, <ParsedVersion as FromStr>::Err> {
        ParsedVersion::from_raw(&self.raw)
    }
}

impl Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.raw)
    }
}

/// A Bloaty version number, such as `1.1`.
#[derive(Debug, Clone, Copy)]
pub struct ParsedVersion {
    major: u8,
    minor: u8,
}

impl ParsedVersion {
    /// Parses a line of the form `Bloaty McBloatface <major>.<minor>`.
    pub fn from_raw(raw: &str) -> Result<Self, String> {
        match &*raw.trim_end().split(' ').collect::<Vec<_>>() {
            ["Bloaty", "McBloatface", ver] => {
                let nums = ver
                    .split('.')
                    .map(FromStr::from_str)
                    .collect::<Result<Vec<u8>, _>>()
                    .map_err(|e| format!("could not parse version component: {e}"))?;
                let [major, minor] = nums.try_conv::<[u8; 2]>().map_err(|e| {
                    format!(
                        "invalid number of version components: expected 2, found {}",
                        e.len()
                    )
                })?;
                Ok(Self { major, minor })
            }
            _ => Err("invalid version format".to_owned()),
        }
    }

    /// The major version number.
    pub fn major(self) -> u8 {
        self.major
    }

    /// The minor version number.
    pub fn minor(self) -> u8 {
        self.minor
    }
}

impl Display for ParsedVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_fmt(format_args!(
            "Bloaty McBloatface {}.{}",
            self.major, self.minor
        ))
    }
}

impl FromStr for ParsedVersion {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_raw(s)
    }
}

/// Bloaty's `--list-sources` output.
#[derive(Debug, Clone)]
pub struct ListSources {
    raw: String,
}

impl Display for ListSources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.raw)
    }
}

impl ListSources {
    /// Parses each line into a source's name and description.
    pub fn parse(&self) -> Result<Vec<ListedSource>, <ListedSource as FromStr>::Err> {
        self.raw.lines().map(ListedSource::from_raw).collect()
    }
}

/// One data source that Bloaty supports.
#[derive(Debug, Clone)]
pub struct ListedSource {
    name: String,
    description: String,
}

impl ListedSource {
    /// Parses a line of the form `<name> <description>`.
    pub fn from_raw(s: &str) -> Result<Self, String> {
        if let Some((name, rest)) = s.split_once(' ') {
            Ok(Self {
                name: name.to_owned(),
                description: rest.trim().to_owned(),
            })
        } else {
            Err("invalid format".to_owned())
        }
    }
}

impl Display for ListedSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_fmt(format_args!("{}: {}", self.name, self.description))
    }
}

impl FromStr for ListedSource {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_raw(s)
    }
}
