//! Checks which processor and operating system exploit mitigations an ELF binary was built with.
//!
//! [`Audit::read`] reads the binary's headers, imports and the first instruction of every
//! function. [`Audit::report`] turns that into a Markdown table with a recommendation for each
//! gap, and names the compile units that keep control-flow protection off.

use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
};

use object::{
    Endianness, Object, ObjectSection, ObjectSymbol, SymbolKind,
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

const ENDBR64: [u8; 4] = [0xf3, 0x0f, 0x1e, 0xfa];
const BTI_C: u32 = 0xd503_245f;
const BTI_JC: u32 = 0xd503_24df;
const PACIASP: u32 = 0xd503_233f;
const PACIBSP: u32 = 0xd503_237f;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Machine {
    X86_64,
    Aarch64,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Relro {
    None,
    Partial,
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Function {
    pub(crate) name: String,
    pub(crate) size: u64,
    pub(crate) landing_pad: bool,
}

/// The mitigations found in one ELF binary.
#[derive(Debug, Clone)]
pub struct Audit {
    pub(crate) machine: Machine,
    pub(crate) rust: bool,
    pub(crate) position_independent: bool,
    pub(crate) relro: Relro,
    pub(crate) nx_stack: bool,
    pub(crate) wx_segments: usize,
    pub(crate) text_relocations: bool,
    pub(crate) search_path: bool,
    /// IBT on x86-64, BTI on AArch64.
    pub(crate) branch_protection: bool,
    /// The shadow stack on x86-64, PAC on AArch64.
    pub(crate) return_protection: bool,
    pub(crate) stack_protector: bool,
    pub(crate) fortified: Vec<String>,
    pub(crate) unfortified: Vec<String>,
    pub(crate) functions: Vec<Function>,
}

/// A compile unit's functions and how many of them lack a landing pad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Unit {
    pub(crate) name: String,
    pub(crate) functions: usize,
    pub(crate) without: usize,
    pub(crate) bytes_without: u64,
}

impl Audit {
    /// Reads the mitigations from a 64-bit ELF file's contents.
    pub fn read(data: &[u8]) -> Result<Self, AuditError> {
        let file = ElfFile64::<Endianness>::parse(data)?;
        let endian = file.endian();
        let header = file.elf_header();
        let machine = match header.e_machine(endian) {
            elf::EM_X86_64 => Machine::X86_64,
            elf::EM_AARCH64 => Machine::Aarch64,
            _ => Machine::Other,
        };

        let mut relro = false;
        let mut bind_now = false;
        let mut nx_stack = false;
        let mut wx_segments = 0;
        let mut text_relocations = false;
        let mut search_path = false;
        let mut features = 0;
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
            if let Some(notes) = segment.notes(endian, data)? {
                for note in notes {
                    let Some(properties) = note?.gnu_properties(endian) else {
                        continue;
                    };
                    for property in properties {
                        let property = property?;
                        if matches!(
                            property.pr_type(),
                            elf::GNU_PROPERTY_X86_FEATURE_1_AND
                                | elf::GNU_PROPERTY_AARCH64_FEATURE_1_AND
                        ) {
                            features = property.data_u32(endian)?;
                        }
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
        let mut seen = HashSet::new();
        let mut functions = Vec::new();
        for symbol in file.symbols() {
            let Ok(name) = symbol.name() else { continue };
            rust |= name.contains("rust_begin_unwind") || name.contains("__rust_");
            stack_protector |= name == "__stack_chk_fail";
            if symbol.kind() != SymbolKind::Text
                || symbol.size() == 0
                || !symbol.is_definition()
                || !seen.insert(symbol.address())
            {
                continue;
            }
            let landing_pad = symbol
                .section_index()
                .and_then(|i| file.section_by_index(i).ok())
                .and_then(|section| {
                    let data = section.data().ok()?;
                    let start = usize::try_from(symbol.address() - section.address()).ok()?;
                    data.get(start..start + 4)
                })
                .is_some_and(|head| is_landing_pad(machine, head));
            functions.push(Function {
                name: name.to_owned(),
                size: symbol.size(),
                landing_pad,
            });
        }

        Ok(Self {
            machine,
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
            branch_protection: features & 1 != 0,
            return_protection: features & 2 != 0,
            stack_protector,
            fortified,
            unfortified,
            functions,
        })
    }

    /// Groups the functions without a landing pad by the compile unit `units` gives for their
    /// symbol, most such functions first.
    pub(crate) fn units<'u>(
        &self,
        units: impl IntoIterator<Item = (&'u str, &'u str)>,
    ) -> Vec<Unit> {
        let mut unit_of = HashMap::new();
        for (unit, symbol) in units {
            unit_of.entry(symbol).or_insert(unit);
        }
        let mut grouped = HashMap::<String, Unit>::new();
        for function in &self.functions {
            let name = unit_of
                .get(function.name.as_str())
                .filter(|u| !u.starts_with('['))
                .map_or_else(|| "(no compile unit)".to_owned(), |u| short_unit(u));
            let unit = grouped.entry(name.clone()).or_insert_with(|| Unit {
                name,
                functions: 0,
                without: 0,
                bytes_without: 0,
            });
            unit.functions += 1;
            if !function.landing_pad {
                unit.without += 1;
                unit.bytes_without += function.size;
            }
        }
        let mut units = grouped
            .into_values()
            .filter(|u| u.without > 0)
            .collect::<Vec<_>>();
        units.sort_by(|a, b| b.without.cmp(&a.without).then_with(|| a.name.cmp(&b.name)));
        units
    }

    /// A Markdown report on `binary`.
    ///
    /// `units` pairs each raw symbol name with its compile unit, as Bloaty's
    /// `compileunits,rawsymbols` sources give them.
    #[must_use]
    pub fn report<'u>(
        &self,
        binary: &str,
        units: impl IntoIterator<Item = (&'u str, &'u str)>,
    ) -> String {
        let units = self.units(units);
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

        let with = self.functions.iter().filter(|f| f.landing_pad).count();
        let (branch, ret, pad, flags) = match self.machine {
            Machine::X86_64 => (
                "Indirect branch tracking (CET IBT)",
                "Shadow stack (CET SHSTK)",
                "`endbr64`",
                "Build every object with `-fcf-protection=full`, or the unstable `-Z cf-protection=full` for Rust.",
            ),
            Machine::Aarch64 => (
                "Branch target identification (BTI)",
                "Pointer authentication (PAC)",
                "a landing pad",
                "Build every object with `-mbranch-protection=standard`, or the unstable `-Z branch-protection=bti,pac-ret` for Rust.",
            ),
            Machine::Other => {
                row(
                    &mut out,
                    "Control-flow protection",
                    "not checked",
                    "BloatViz checks it on x86-64 and AArch64 only.",
                );
                return out;
            }
        };
        let branch_status = format!(
            "{}; {with} of {} functions start with {pad}",
            on(self.branch_protection),
            self.functions.len()
        );
        let branch_advice = if self.branch_protection {
            String::new()
        } else {
            format!(
                "{flags} The linker turns it off if any object lacks it. See the compile units below."
            )
        };
        row(&mut out, branch, &branch_status, &branch_advice);
        row(
            &mut out,
            ret,
            on(self.return_protection),
            if self.return_protection {
                ""
            } else {
                "The same flags. It also needs kernel and libc support at run time."
            },
        );

        if !self.branch_protection && !units.is_empty() {
            let _ = write!(
                out,
                "\n## Compile units without landing pads\n\n\
                 Functions an indirect branch can reach must start with {pad}. \
                 These compile units have the most functions without one.\n\n\
                 | Compile unit | Functions | Without {pad} | Bytes without |\n|---|--:|--:|--:|\n"
            );
            for unit in units.iter().take(15) {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} | {} |",
                    unit.name, unit.functions, unit.without, unit.bytes_without
                );
            }
            if units.len() > 15 {
                let _ = writeln!(out, "\n{} more compile units.", units.len() - 15);
            }
        }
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

fn is_landing_pad(machine: Machine, head: &[u8]) -> bool {
    match machine {
        Machine::X86_64 => head.starts_with(&ENDBR64),
        Machine::Aarch64 => <[u8; 4]>::try_from(head)
            .map(u32::from_le_bytes)
            .is_ok_and(|w| matches!(w, BTI_C | BTI_JC | PACIASP | PACIBSP)),
        Machine::Other => false,
    }
}

/// A compile unit's name without Rust's codegen unit suffix or the registry and toolchain prefix.
fn short_unit(unit: &str) -> String {
    let unit = unit.split("/@/").next().unwrap_or(unit);
    for marker in ["/registry/src/", "/rustlib/src/rust/"] {
        if let Some((_, rest)) = unit.split_once(marker) {
            return match marker {
                "/registry/src/" => rest.split_once('/').map_or(rest, |(_, r)| r).to_owned(),
                _ => rest.to_owned(),
            };
        }
    }
    unit.to_owned()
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

    fn function(name: &str, size: u64, landing_pad: bool) -> Function {
        Function {
            name: name.to_owned(),
            size,
            landing_pad,
        }
    }

    fn audit(machine: Machine, rust: bool, functions: Vec<Function>) -> Audit {
        Audit {
            machine,
            rust,
            position_independent: true,
            relro: Relro::Full,
            nx_stack: true,
            wx_segments: 0,
            text_relocations: false,
            search_path: false,
            branch_protection: false,
            return_protection: false,
            stack_protector: false,
            fortified: vec![],
            unfortified: vec!["memcpy".to_owned()],
            functions,
        }
    }

    #[test]
    fn report_lists_each_mitigation_with_advice_for_gaps() {
        let report = Audit {
            relro: Relro::Partial,
            wx_segments: 1,
            ..audit(Machine::X86_64, false, vec![])
        }
        .report("demo", []);
        assert!(report.contains("| Position-independent code (ASLR) | on |  |"));
        assert!(report.contains("| RELRO | partial | Link with `-z now`"));
        assert!(report.contains("| Writable and executable segments | 1 |"));
        assert!(report.contains("| FORTIFY_SOURCE | no `_chk` imports; plain: `memcpy` |"));
    }

    #[test]
    fn landing_pads_match_each_machine() {
        assert!(is_landing_pad(Machine::X86_64, &ENDBR64));
        assert!(!is_landing_pad(Machine::X86_64, &[0x55, 0x48, 0x89, 0xe5]));
        assert!(is_landing_pad(Machine::Aarch64, &BTI_C.to_le_bytes()));
        assert!(is_landing_pad(Machine::Aarch64, &PACIASP.to_le_bytes()));
        assert!(!is_landing_pad(Machine::Aarch64, &ENDBR64));
        assert!(!is_landing_pad(Machine::Other, &ENDBR64));
    }

    #[test]
    fn unit_names_drop_rust_suffixes_and_prefixes() {
        assert_eq!(
            short_unit("bloatviz/src/lib.rs/@/bloatviz.e85-cgu.0"),
            "bloatviz/src/lib.rs"
        );
        assert_eq!(
            short_unit("/home/u/.cargo/registry/src/index.crates.io-19/bpaf-0.9.20/src/lib.rs/@/x"),
            "bpaf-0.9.20/src/lib.rs"
        );
        assert_eq!(
            short_unit("/home/u/.rustup/toolchains/t/lib/rustlib/src/rust/library/core/src/lib.rs"),
            "library/core/src/lib.rs"
        );
        assert_eq!(short_unit("legacy.c"), "legacy.c");
    }

    #[test]
    fn units_rank_functions_without_landing_pads() {
        let audit = audit(
            Machine::X86_64,
            false,
            vec![
                function("a1", 10, false),
                function("a2", 20, true),
                function("b1", 5, false),
                function("b2", 6, false),
                function("lost", 7, false),
                function("clean", 8, true),
            ],
        );
        let units = audit.units([
            ("a.c", "a1"),
            ("a.c", "a2"),
            ("b.c", "b1"),
            ("b.c", "b2"),
            ("[section .text]", "lost"),
            ("c.c", "clean"),
        ]);
        let got = units
            .iter()
            .map(|u| (u.name.as_str(), u.functions, u.without, u.bytes_without))
            .collect::<Vec<_>>();
        assert_eq!(
            got,
            [
                ("b.c", 2, 2, 11),
                ("(no compile unit)", 1, 1, 7),
                ("a.c", 2, 1, 10)
            ]
        );
    }

    #[test]
    fn report_names_the_units_that_block_ibt() {
        let audit = audit(
            Machine::X86_64,
            false,
            vec![function("f", 4, true), function("g", 9, false)],
        );
        let report = audit.report("demo", [("ok.c", "f"), ("legacy.c", "g")]);
        assert!(report.starts_with("# Mitigation audit: demo\n"));
        assert!(report.contains(
            "| Indirect branch tracking (CET IBT) | off; 1 of 2 functions start with `endbr64` |"
        ));
        assert!(report.contains("| `legacy.c` | 1 | 1 | 9 |"));
        assert!(!report.contains("`ok.c`"));
        assert!(
            report.contains(
                "| Stack protector | not linked | Build with `-fstack-protector-strong`. |"
            )
        );
    }

    #[test]
    fn report_tailors_advice_to_rust() {
        let report = audit(Machine::Aarch64, true, vec![]).report("demo", []);
        assert!(report.contains("Rust adds no canaries"));
        assert!(report.contains("Doesn't apply to Rust code"));
        assert!(report.contains("Branch target identification (BTI)"));
        assert!(!report.contains("## Compile units"));
    }

    #[test]
    fn report_skips_control_flow_on_other_machines() {
        let report = audit(Machine::Other, false, vec![]).report("demo", []);
        assert!(report.contains("| Control-flow protection | not checked |"));
        assert!(!report.contains("IBT"));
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
        assert_eq!(audit.machine, Machine::X86_64);
        assert!(audit.rust);
        assert!(audit.position_independent);
        assert!(audit.nx_stack);
        assert!(!audit.functions.is_empty());
    }

    /// Links one object built with `-fcf-protection=full` and one without, as a C compiler would.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn one_object_without_ibt_turns_it_off() {
        let dir = std::env::temp_dir().join(format!("bloatviz-audit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("on.c"),
            "int on(int x) { return x + 1; }\nint main(void) { return 0; }\n",
        )
        .unwrap();
        std::fs::write(dir.join("off.c"), "int off(int x) { return x * 2; }\n").unwrap();
        let cc = |args: &[&str]| {
            let ok = std::process::Command::new("cc")
                .current_dir(&dir)
                .args(args)
                .status()
                .unwrap()
                .success();
            assert!(ok, "cc {args:?} failed");
        };
        cc(&["-O2", "-fcf-protection=full", "-c", "on.c"]);
        cc(&["-O2", "-fcf-protection=none", "-c", "off.c"]);
        cc(&["-fcf-protection=full", "on.o", "off.o", "-o", "mixed"]);
        cc(&["-O2", "-fcf-protection=full", "on.c", "-o", "clean"]);
        let mixed = Audit::read(&std::fs::read(dir.join("mixed")).unwrap()).unwrap();
        let clean = Audit::read(&std::fs::read(dir.join("clean")).unwrap()).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();

        let pad = |audit: &Audit, name: &str| {
            audit
                .functions
                .iter()
                .find(|f| f.name == name)
                .unwrap()
                .landing_pad
        };
        assert!(!mixed.branch_protection);
        assert!(pad(&mixed, "on"));
        assert!(!pad(&mixed, "off"));
        assert!(clean.branch_protection);
        assert!(clean.return_protection);
    }
}
