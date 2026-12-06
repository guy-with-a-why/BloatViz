//! Checks which processor and operating system exploit mitigations an ELF binary was built with.
//!
//! [`Audit::read`] reads the binary's headers and imports. [`Audit::report`] turns them into a
//! Markdown table with a recommendation for each gap.

use std::{collections::HashSet, fmt::Write as _};

use object::{
    Endianness, Object, ObjectSymbol,
    elf::{self, DynamicFlags, DynamicFlags1},
    read::elf::{Dyn, ElfFile64, FileHeader, ProgramHeader},
};
use thiserror::Error;

/// libc functions that `_FORTIFY_SOURCE` swaps for a checked `__*_chk` variant.
const FORTIFIABLE: &[&str] = &[
    "fgets",
    "getcwd",
    "gets",
    "mbstowcs",
    "memcpy",
    "memmove",
    "memset",
    "poll",
    "printf",
    "fprintf",
    "read",
    "readlink",
    "realpath",
    "recv",
    "recvfrom",
    "snprintf",
    "sprintf",
    "stpcpy",
    "strcat",
    "strcpy",
    "strncat",
    "strncpy",
    "vsnprintf",
    "vsprintf",
    "wcscpy",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Relro {
    None,
    Partial,
    Full,
}

/// The mitigations found in one ELF binary.
#[derive(Debug, Clone)]
pub struct Audit {
    pub(crate) rust: bool,
    pub(crate) position_independent: bool,
    pub(crate) relro: Relro,
    pub(crate) nx_stack: bool,
    pub(crate) wx_segments: usize,
    pub(crate) text_relocations: bool,
    pub(crate) search_path: bool,
    pub(crate) stack_protector: bool,
    pub(crate) fortified: Vec<String>,
    pub(crate) unfortified: Vec<String>,
}

impl Audit {
    /// Reads the mitigations from a 64-bit ELF file's contents.
    pub fn read(data: &[u8]) -> Result<Self, AuditError> {
        let file = ElfFile64::<Endianness>::parse(data)?;
        let endian = file.endian();
        let header = file.elf_header();

        let mut relro = false;
        let mut bind_now = false;
        let mut nx_stack = false;
        let mut wx_segments = 0;
        let mut text_relocations = false;
        let mut search_path = false;
        for segment in file.elf_program_headers() {
            let kind = segment.p_type(endian);
            let flags = segment.p_flags(endian);
            if kind == elf::PT_GNU_RELRO {
                relro = true;
            } else if kind == elf::PT_GNU_STACK {
                nx_stack = !flags.contains(elf::PF_X);
            } else if kind == elf::PT_LOAD && flags.contains(elf::PF_W | elf::PF_X) {
                wx_segments += 1;
            }
            if let Some(dynamic) = segment.dynamic(endian, data)? {
                for entry in dynamic {
                    let value = entry.d_val(endian);
                    match entry.d_tag(endian) {
                        elf::DT_BIND_NOW => bind_now = true,
                        elf::DT_FLAGS => {
                            bind_now |= DynamicFlags(value).contains(elf::DF_BIND_NOW);
                            text_relocations |= DynamicFlags(value).contains(elf::DF_TEXTREL);
                        }
                        elf::DT_FLAGS_1 => bind_now |= DynamicFlags1(value).contains(elf::DF_1_NOW),
                        elf::DT_TEXTREL => text_relocations = true,
                        elf::DT_RPATH | elf::DT_RUNPATH => search_path = true,
                        _ => {}
                    }
                }
            }
        }

        let imports = file
            .dynamic_symbols()
            .filter(|s| s.is_undefined())
            .filter_map(|s| s.name().ok())
            .collect::<HashSet<_>>();
        let mut fortified = imports
            .iter()
            .filter(|n| n.starts_with("__") && n.ends_with("_chk"))
            .map(|n| (*n).to_owned())
            .collect::<Vec<_>>();
        fortified.sort();
        let unfortified = FORTIFIABLE
            .iter()
            .filter(|n| imports.contains(**n))
            .map(|n| (*n).to_owned())
            .collect();

        let mut rust = false;
        let mut stack_protector = imports.contains("__stack_chk_fail");
        for symbol in file.symbols() {
            let Ok(name) = symbol.name() else { continue };
            rust |= name.contains("rust_begin_unwind") || name.contains("__rust_");
            stack_protector |= name == "__stack_chk_fail";
        }
        Ok(Self {
            rust,
            position_independent: header.e_type(endian) == elf::ET_DYN,
            relro: match (relro, bind_now) {
                (false, _) => Relro::None,
                (true, false) => Relro::Partial,
                (true, true) => Relro::Full,
            },
            nx_stack,
            wx_segments,
            text_relocations,
            search_path,
            stack_protector,
            fortified,
            unfortified,
        })
    }

    /// A Markdown report on `binary`.
    #[must_use]
    pub fn report(&self, binary: &str) -> String {
        let mut out = format!(
            "# Mitigation audit: {binary}\n\n| Mitigation | Status | Recommendation |\n|---|---|---|\n"
        );
        row(
            &mut out,
            "Position-independent code (ASLR)",
            on(self.position_independent),
            if self.position_independent {
                ""
            } else {
                "Link with `-pie` so ASLR can move the image."
            },
        );
        row(
            &mut out,
            "RELRO",
            match self.relro {
                Relro::Full => "full",
                Relro::Partial => "partial",
                Relro::None => "off",
            },
            match self.relro {
                Relro::Full => "",
                Relro::Partial => "Link with `-z now` so the GOT turns read-only before `main`.",
                Relro::None => "Link with `-z relro -z now`.",
            },
        );
        row(
            &mut out,
            "Non-executable stack",
            on(self.nx_stack),
            if self.nx_stack {
                ""
            } else {
                "Find the object that asks for an executable stack, usually assembly without a `.note.GNU-stack` section, or link with `-z noexecstack`."
            },
        );
        row(
            &mut out,
            "Writable and executable segments",
            &count(self.wx_segments),
            if self.wx_segments == 0 {
                ""
            } else {
                "Keep code and data in separate segments. A writable, executable segment defeats NX."
            },
        );
        row(
            &mut out,
            "Text relocations",
            if self.text_relocations {
                "present"
            } else {
                "none"
            },
            if self.text_relocations {
                "Rebuild the objects with `-fPIC`. Text relocations leave code writable while it loads."
            } else {
                ""
            },
        );
        row(
            &mut out,
            "RPATH or RUNPATH",
            if self.search_path { "set" } else { "none" },
            if self.search_path {
                "Drop it, or make it absolute and root-owned. A relative or writable path lets an attacker plant libraries (CWE-426)."
            } else {
                ""
            },
        );
        row(
            &mut out,
            "Stack protector",
            if self.stack_protector {
                "linked"
            } else {
                "not linked"
            },
            match (self.stack_protector, self.rust) {
                (true, _) => "",
                (false, true) => {
                    "Rust adds no canaries. Build any C or C++ objects with `-fstack-protector-strong`, and keep `unsafe` blocks small and fuzzed."
                }
                (false, false) => "Build with `-fstack-protector-strong`.",
            },
        );
        let fortify = if self.fortified.is_empty() {
            format!("no `_chk` imports; plain: {}", list(&self.unfortified))
        } else {
            format!(
                "{} `_chk` imports; plain: {}",
                self.fortified.len(),
                list(&self.unfortified)
            )
        };
        row(
            &mut out,
            "FORTIFY_SOURCE",
            &fortify,
            match (self.unfortified.is_empty(), self.rust) {
                (true, _) => "",
                (false, true) => {
                    "Doesn't apply to Rust code. Build any C or C++ objects with `-O2 -D_FORTIFY_SOURCE=3`."
                }
                (false, false) => "Build with `-O2 -D_FORTIFY_SOURCE=3`.",
            },
        );

        out
    }
}

/// The binary couldn't be audited.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum AuditError {
    /// The file isn't a 64-bit ELF file, or is malformed.
    #[error("couldn't read the binary as 64-bit ELF")]
    Parse(#[from] object::read::Error),
}

fn row(out: &mut String, name: &str, status: &str, advice: &str) {
    let _ = writeln!(out, "| {name} | {status} | {advice} |");
}

fn on(enabled: bool) -> &'static str {
    if enabled { "on" } else { "off" }
}

fn count(n: usize) -> String {
    if n == 0 {
        "none".to_owned()
    } else {
        n.to_string()
    }
}

fn list(names: &[String]) -> String {
    if names.is_empty() {
        "none".to_owned()
    } else {
        names
            .iter()
            .map(|n| format!("`{n}`"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn audit(rust: bool) -> Audit {
        Audit {
            rust,
            position_independent: true,
            relro: Relro::Full,
            nx_stack: true,
            wx_segments: 0,
            text_relocations: false,
            search_path: false,
            stack_protector: false,
            fortified: vec![],
            unfortified: vec!["memcpy".to_owned()],
        }
    }

    #[test]
    fn report_lists_each_mitigation_with_advice_for_gaps() {
        let report = Audit {
            relro: Relro::Partial,
            wx_segments: 1,
            ..audit(false)
        }
        .report("demo");
        assert!(report.starts_with("# Mitigation audit: demo\n"));
        assert!(report.contains("| Position-independent code (ASLR) | on |  |"));
        assert!(report.contains("| RELRO | partial | Link with `-z now`"));
        assert!(report.contains("| Writable and executable segments | 1 |"));
        assert!(
            report.contains(
                "| Stack protector | not linked | Build with `-fstack-protector-strong`. |"
            )
        );
        assert!(report.contains("| FORTIFY_SOURCE | no `_chk` imports; plain: `memcpy` |"));
    }

    #[test]
    fn report_tailors_advice_to_rust() {
        let report = audit(true).report("demo");
        assert!(report.contains("Rust adds no canaries"));
        assert!(report.contains("Doesn't apply to Rust code"));
    }

    #[test]
    fn non_elf_input_is_an_error() {
        assert!(matches!(
            Audit::read(b"not an ELF file"),
            Err(AuditError::Parse(_))
        ));
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn reads_this_test_binary() {
        let audit = Audit::read(&std::fs::read(std::env::current_exe().unwrap()).unwrap()).unwrap();
        assert!(audit.rust);
        assert!(audit.position_independent);
        assert!(audit.nx_stack);
        assert_eq!(audit.wx_segments, 0);
    }
}
