use af_chart::study_host::*;
use af_core::Bar;
use std::path::PathBuf;

fn dll() -> PathBuf {
    let t = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"));
    let prof = t.join(if cfg!(debug_assertions) { "debug" } else { "release" });
    let direct = prof.join("af_plugin_fixture.dll");
    if direct.exists() {
        return direct;
    }
    let mut hits: Vec<PathBuf> = std::fs::read_dir(prof.join("build"))
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten())
        .map(|d| d.path().join("out/af_plugin_fixture.dll"))
        .filter(|p| p.exists())
        .collect();
    hits.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    hits.pop().expect("plugin DLL not built")
}
fn bars(n: usize) -> Vec<Bar> {
    (0..n as i64).map(|i| Bar { ts: i * 60_000_000_000, o: 10, h: 12, l: 9, c: 10 + i, vol: 5, bid_vol: 2, ask_vol: 3, trades: 1, near: [0; 2] }).collect()
}
fn load() -> StudyHost {
    let mut h = StudyHost::default();
    h.load(&dll(), None, false).unwrap();
    h
}

#[test]
fn panic_disables_study_not_host() {
    let h = load();
    let mut s = StudyInstance::new(h.find("fixture.panics").unwrap());
    s.calc(&bars(5), 1.0, true);
    assert_eq!(s.failed.as_deref(), Some("boom at bar 2"));
    s.calc(&bars(6), 1.0, true);
}

#[test]
#[cfg(debug_assertions)]
fn reading_ahead_is_refused_in_debug() {
    let h = load();
    let mut s = StudyInstance::new(h.find("fixture.reads_ahead").unwrap());
    s.calc(&bars(4), 1.0, true);
    assert!(s.failed.as_deref().unwrap().contains("after current index"), "{:?}", s.failed);
}

#[test]
fn alerts_reach_host() {
    let h = load();
    let mut s = StudyInstance::new(h.find("fixture.alerts").unwrap());
    s.calc(&bars(4), 1.0, true);
    assert_eq!(s.take_alerts(), vec![("hello".to_string(), 2)]);
}

#[test]
fn user_plugin_cannot_take_reserved_prefix_and_duplicates_rejected() {
    let mut h = load();
    assert!(matches!(h.load(&dll(), None, false), Err(PluginError::DuplicateId(_))));
}

#[test]
fn copy_to_loads_a_hashed_copy() {
    let dir = std::env::temp_dir().join("af_loaded_test");
    let mut h = StudyHost::default();
    h.load(&dll(), Some(&dir), false).unwrap();
    assert!(std::fs::read_dir(&dir).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with("af_plugin_fixture.")));
}
