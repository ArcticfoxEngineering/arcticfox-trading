use af_sdk::{export_studies, rgb, Ctx, Draw};

fn panics(sc: &mut Ctx) {
    sc.subgraph(0, "x", Draw::Line, rgb(1, 2, 3), 1);
    if sc.set_defaults() { return; }
    if sc.index() == 2 {
        panic!("boom at bar 2");
    }
    let i = sc.index();
    sc.sg(0)[i] = 1.0;
}

fn reads_ahead(sc: &mut Ctx) {
    sc.subgraph(0, "x", Draw::Line, rgb(1, 2, 3), 1);
    if sc.set_defaults() { return; }
    let i = sc.index();
    let v = sc.close(i + 1);
    sc.sg(0)[i] = v;
}

fn alerts_once(sc: &mut Ctx) {
    sc.subgraph(0, "x", Draw::Line, rgb(1, 2, 3), 1);
    if sc.set_defaults() { return; }
    if sc.index() == 1 {
        sc.alert("hello", 2);
    }
}

export_studies! {
    ("fixture.panics", "Panics", 1, panics),
    ("fixture.reads_ahead", "Reads ahead", 1, reads_ahead),
    ("fixture.alerts", "Alerts", 1, alerts_once),
}
