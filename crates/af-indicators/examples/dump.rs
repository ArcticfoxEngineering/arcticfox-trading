use af_chart::study_host::{StudyHost, StudyInstance};

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("folder with the two indicator DLLs"));
    let mut h = StudyHost::default();
    for n in ["arcticfox_studies_64.dll", "arcticfox_indicators_64.dll"] { h.load(&dir.join(n), Some(&std::env::temp_dir().join("af_dump")), true).expect(n); }
    for i in h.all() {
        let x = StudyInstance::new(i);
        let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        let inp: Vec<String> = x.inputs().iter().map(|d| format!("{{\"name\":{},\"kind\":{},\"def\":{},\"min\":{},\"max\":{},\"choices\":[{}]}}", q(&d.name), d.kind, d.value, d.min, d.max, d.choices.iter().map(|c| q(c)).collect::<Vec<_>>().join(","))).collect();
        let sub: Vec<String> = x.subgraphs().iter().filter(|s| !s.name.is_empty()).map(|s| q(&s.name)).collect();
        println!("{{\"id\":{},\"name\":{},\"inputs\":[{}],\"subs\":[{}]}}", q(&i.id), q(&i.name), inp.join(","), sub.join(","));
    }
}
