#![forbid(unsafe_code)]
use fleet_management::*;
use std::path::Path;

fn main() {
    let root = std::env::args()
        .nth(1)
        .unwrap_or_else(|| format!("{}/sigmaos-work", std::env::var("HOME").unwrap_or_default()));
    let comps = scan_fleet(Path::new(&root));
    let (e, s, p, r) = summarize(&comps);
    println!("fleet: {} components at {root}", comps.len());
    println!("states: empty={e} stub={s} partial={p} real={r}");
    let work = needs_work(&comps);
    println!("needs work (stub/partial w/o tests): {}", work.len());
    for c in work.iter().take(15) {
        println!("  {} ({} lines)", c.name, c.lib_lines);
    }
    let dirty = dirty(&comps);
    println!("dirty repos: {}", dirty.len());
    for c in dirty.iter().take(10) {
        println!("  {}", c.name);
    }
    let real_pct = if comps.is_empty() {
        0
    } else {
        r * 100 / comps.len()
    };
    println!("real coverage: {real_pct}%");
}
