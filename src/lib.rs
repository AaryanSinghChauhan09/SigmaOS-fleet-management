#![forbid(unsafe_code)]
//! SigmaOS-fleet-management — component fleet inventory.
//!
//! Scans a fleet root (e.g. ~/sigmaos-work) for SigmaOS-*
//! component repos, classifies implementation state (real vs
//! stub vs empty), checks git cleanliness, and reports coverage.

use std::path::{Path, PathBuf};

/// A fleet component repo.
#[derive(Debug, Clone)]
pub struct Component {
    pub name: String,
    pub path: PathBuf,
    pub lib_lines: usize,
    pub state: ImplState,
    pub git_clean: Option<bool>,
    pub has_tests: bool,
    pub has_clippy_clean: bool, // can't know without running; placeholder=false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ImplState {
    Empty,
    Stub,
    Partial,
    Real,
}

/// Count non-empty, non-comment lines in a Rust file (rough impl size).
pub fn count_code_lines(path: &Path) -> usize {
    let Ok(text) = std::fs::read_to_string(path) else {
        return 0;
    };
    text.lines()
        .map(str::trim)
        .filter(|l| {
            !l.is_empty() && !l.starts_with("//") && !l.starts_with("/*") && !l.starts_with("*")
        })
        .count()
}

/// Classify a lib.rs by size heuristics.
pub fn classify(lines: usize) -> ImplState {
    match lines {
        0..=10 => ImplState::Empty,
        11..=60 => ImplState::Stub,
        61..=200 => ImplState::Partial,
        _ => ImplState::Real,
    }
}

/// Does lib.rs contain #[cfg(test)] or #[test]?
pub fn has_tests(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .map(|t| t.contains("#[test]") || t.contains("# [test]"))
        .unwrap_or(false)
}

/// Scan one component dir.
pub fn scan_component(dir: &Path) -> Option<Component> {
    let name = dir.file_name()?.to_string_lossy().to_string();
    if !name.starts_with("SigmaOS-") {
        return None;
    }
    let lib = dir.join("src/lib.rs");
    let lines = count_code_lines(&lib);
    let state = classify(lines);
    // git cleanliness
    let git_clean = if dir.join(".git").exists() {
        std::process::Command::new("git")
            .args(["-C"])
            .arg(dir)
            .args(["status", "--porcelain"])
            .output()
            .ok()
            .map(|o| o.stdout.is_empty())
    } else {
        None
    };
    Some(Component {
        name,
        path: dir.to_path_buf(),
        lib_lines: lines,
        state,
        git_clean,
        has_tests: has_tests(&lib),
        has_clippy_clean: false,
    })
}

/// Scan a fleet root.
pub fn scan_fleet(root: &Path) -> Vec<Component> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(root) else {
        return out;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(c) = scan_component(&p) {
                out.push(c);
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Fleet summary counts by state.
pub fn summarize(comps: &[Component]) -> (usize, usize, usize, usize) {
    let mut counts = [0usize; 4];
    for c in comps {
        counts[match c.state {
            ImplState::Empty => 0,
            ImplState::Stub => 1,
            ImplState::Partial => 2,
            ImplState::Real => 3,
        }] += 1;
    }
    (counts[0], counts[1], counts[2], counts[3])
}

/// Components needing attention: stubs/partials without tests.
pub fn needs_work(comps: &[Component]) -> Vec<&Component> {
    comps
        .iter()
        .filter(|c| matches!(c.state, ImplState::Stub | ImplState::Partial) && !c.has_tests)
        .collect()
}

/// Dirty repos.
pub fn dirty(comps: &[Component]) -> Vec<&Component> {
    comps
        .iter()
        .filter(|c| c.git_clean == Some(false))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn classify_states() {
        assert_eq!(classify(0), ImplState::Empty);
        assert_eq!(classify(30), ImplState::Stub);
        assert_eq!(classify(100), ImplState::Partial);
        assert_eq!(classify(500), ImplState::Real);
    }

    #[test]
    fn scan_fixture() {
        let d = std::env::temp_dir().join(format!("fleet-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let comp = d.join("SigmaOS-testcomp");
        fs::create_dir_all(comp.join("src")).unwrap();
        fs::write(comp.join("src/lib.rs"),
            "// SPDX\n//! docs\n\npub fn a() -> u32 { 1 }\npub fn b() -> u32 { 2 }\npub fn c() -> u32 { 3 }\npub fn d() -> u32 { 4 }\npub fn e() -> u32 { 5 }\npub fn f() -> u32 { 6 }\npub fn g() -> u32 { 7 }\npub fn h() -> u32 { 8 }\npub fn i() -> u32 { 9 }\npub fn j() -> u32 { 10 }\npub fn k() -> u32 { 11 }\npub fn l() -> u32 { 12 }\n\n#[cfg(test)]\nmod t { #[test] fn x() {} }\n").unwrap();
        let c = scan_component(&comp).unwrap();
        assert_eq!(c.name, "SigmaOS-testcomp");
        assert_eq!(c.state, ImplState::Stub); // few code lines
        assert!(c.has_tests);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn summary_counts() {
        let comps = vec![
            Component {
                name: "a".into(),
                path: PathBuf::from("/x"),
                lib_lines: 500,
                state: ImplState::Real,
                git_clean: Some(true),
                has_tests: true,
                has_clippy_clean: false,
            },
            Component {
                name: "b".into(),
                path: PathBuf::from("/y"),
                lib_lines: 30,
                state: ImplState::Stub,
                git_clean: Some(false),
                has_tests: false,
                has_clippy_clean: false,
            },
        ];
        let (e, s, p, r) = summarize(&comps);
        assert_eq!((e, s, p, r), (0, 1, 0, 1));
        assert_eq!(needs_work(&comps).len(), 1);
        assert_eq!(dirty(&comps).len(), 1);
    }
}
