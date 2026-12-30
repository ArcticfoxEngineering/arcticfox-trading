use af_chart::study_host::{CalcIn, HostData, StudyInfo, StudyInstance};
use af_core::Bar;
use af_script::{compile, help, names, samples, starter};
use af_sdk::sys::*;
use std::cell::RefCell;
use std::rc::Rc;

const HOUR: i64 = 3_600_000_000_000;
fn bar(i: usize, o: i64, h: i64, l: i64, c: i64, v: u64) -> Bar {
    Bar { ts: i as i64 * HOUR, o, h, l, c, vol: v, trades: 3, bid_vol: v / 3, ask_vol: v - v / 3, near: [0; 2] }
}
fn flat(c: &[i64]) -> Vec<Bar> {
    c.iter().enumerate().map(|(i, c)| bar(i, *c, *c, *c, *c, 10)).collect()
}
fn walk(n: usize) -> Vec<Bar> {
    let (mut x, mut p, mut v) = (7u64, 1000i64, vec![]);
    for i in 0..n {
        let mut r = |m: u64| { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((x >> 33) % m) as i64 };
        let o = p;
        p += r(21) - 10;
        let (h, l) = (o.max(p) + r(5), o.min(p) - r(5));
        v.push(bar(i, o, h, l, p, 30 + r(500) as u64));
    }
    v
}
fn study(src: &str) -> StudyInstance {
    let s = compile(src, "Test").unwrap_or_else(|e| panic!("{e}\n{src}"));
    StudyInstance::new(&StudyInfo::script("own.test", "Test", starter(Rc::new(s))))
}
fn plots(src: &str, bars: &[Bar]) -> Vec<Vec<f64>> {
    let mut s = study(src);
    s.calc(bars, 1.0, true);
    assert_eq!(s.failed, None, "{src}");
    (0..s.subgraphs().len()).map(|k| s.output(k).to_vec()).collect()
}
fn last(lines: &str, e: &str, bars: &[Bar]) -> f64 {
    *plots(&format!("{lines}\nplot({e})"), bars)[0].last().unwrap()
}
fn wrong(src: &str) -> (usize, String) {
    match compile(src, "Test") { Err(e) => (e.at.0, e.text), Ok(_) => panic!("this should be wrong: {src}") }
}

#[test]
fn numbers_and_the_order_of_operations() {
    let b = flat(&[5]);
    for (e, v) in [("1 + 2 * 3 ^ 2", 19.0), ("-(2 - 5) * 2", 6.0), ("10 - 4 - 3", 3.0), ("2 * -3", -6.0), ("-2 ^ 2", -4.0), ("7 % 4", 3.0), ("-1 % 5", 4.0), ("1 < 2 and not (3 < 2)", 1.0), ("0 or 2 >= 2", 1.0),
        ("1 > 2 ? 5 : 2 > 1 ? 6 : 7", 6.0), ("round(3.14159, 2)", 3.14), ("max(1, 9, 4) - min(3, 2)", 7.0), ("avg(1, 2, 6)", 3.0), ("int(-2.7) + floor(-2.7) + ceil(2.1)", -2.0), ("nz(na, 4) + nz(3, 9)", 7.0), ("is_na(1 / 0)", 1.0), ("0.1 + 0.2 == 0.3", 1.0),
        ("09:30", 34_200.0), ("#0000ff", 255.0), ("mix(#000000, #ffffff, 0)", 0.0)] {
        assert_eq!(last("", e, &b), v, "{e}");
    }
    assert_eq!(last("", "2 > 1 ? 10:20", &b), 10.0);
}

#[test]
fn names_keep_their_values_from_bar_to_bar() {
    let b = flat(&[5, 7, 6, 9, 9]);
    assert_eq!(plots("var n = 0\nif close > close[1] { n += 1 }\nplot(n)\nplot(n[1])\nplot(close[2])", &b)[0], [0.0, 1.0, 1.0, 2.0, 2.0]);
    let v = plots("if close > 6 { level = close }\nplot(level)\nplot(level[1])", &b);
    assert!(v[0][0].is_nan() && v[1][1].is_nan());
    assert_eq!((v[0][1..].to_vec(), v[1][2..].to_vec()), (vec![7.0, 7.0, 9.0, 9.0], vec![7.0, 7.0, 9.0]));
    assert_eq!(plots("var a = close\nplot(a)", &b)[0], [5.0; 5]);
}

#[test]
fn loops_functions_and_blocks() {
    let b = flat(&[1, 2, 3, 4, 5, 6]);
    assert_eq!(last("s = 0\nfor k = 0 to 3 { s += close[k] }", "s", &b), 18.0);
    assert_eq!(last("s = 0\nfor k = 10 to 0 step -2 {\n  if k == 6 { continue }\n  if k < 3 { break }\n  s += k\n}", "s", &b), 22.0);
    assert_eq!(last("s = 1\nwhile s < 100 { s *= 3 }", "s", &b), 243.0);
    assert_eq!(last("function twice(x) { return 2 * x }\nfunction f(x, y) {\n  if x > y { return x }\n  return twice(y)\n}", "f(close, 10) + f(20, 1)", &b), 40.0);
    assert_eq!(last("a = count_up(1)\nb = count_up(10)\nfunction count_up(by) { var n = 0\n n += by\n return n }", "a + b", &b), 66.0);
    assert_eq!(last("if close > 100 { x = 1 }\nelse if close > 5 { x = 2 }\nelse { x = 3 }", "x", &b), 2.0);
    let long = |n: usize| format!("if close == 1000 {{ x = 0 }}\n{}else {{ x = 7 }}", (0..n).map(|k| format!("else if close == {} {{ x = {k} }}\n", 1001 + k)).collect::<String>());
    let s = long(200);
    std::thread::Builder::new().stack_size(1 << 20).spawn(move || assert_eq!(last(&s, "x", &flat(&[1, 2])), 7.0)).unwrap().join().unwrap();
    assert!(compile(&format!("{}\nplot(x)", long(300)), "Test").is_err());
}

#[test]
fn averages_and_windows() {
    let b = flat(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    for (e, v) in [("sma(close, 4)", 8.5), ("sum(close * 2, 3)", 54.0), ("wma(close, 3)", 9.333333333333334), ("highest(close, 5) - lowest(close, 5)", 4.0), ("lowest_bars(close, 5)", 4.0), ("median(close, 4)", 8.5), ("change(close, 3)", 3.0),
        ("linreg(close, 5)", 10.0), ("linreg(close, 5, 2)", 12.0), ("slope(close, 5)", 1.0), ("percent_rank(close, 5)", 100.0), ("count(close > 7, 5)", 3.0), ("bars_since(close == 6)", 4.0), ("value_when(close % 3 == 0, close)", 9.0),
        ("value_when(close % 3 == 0, close, 2)", 3.0), ("correlation(close, -close, 5)", -1.0), ("cum(1)", 10.0), ("rising(close, 5)", 1.0), ("rsi(close, 3)", 100.0), ("vwap()", 5.5), ("hma(close, 4)", 10.0), ("stoch(5)", 100.0)] {
        let x = last("", e, &b);
        assert!((x - v).abs() < 1e-9, "{e}: {x}, not {v}");
    }
    let dev = last("", "stdev(close, 4)", &b);
    assert!((dev - 1.25f64.sqrt()).abs() < 1e-12);
    assert!(plots("plot(sma(close, 4))", &b)[0][..3].iter().all(|v| v.is_nan()));
    let ema = plots("plot(ema(close, 3))", &b);
    assert_eq!(ema[0][..3], [1.0, 1.5, 2.25]);
    let w = plots("plot(rma(close, 3))", &b);
    assert_eq!((w[0][2], w[0][3]), (2.0, 2.0 + 2.0 / 3.0));
}

#[test]
fn crossings_and_turning_points() {
    let b = flat(&[5, 3, 6, 8, 7, 4, 4, 9]);
    let v = plots("plot(crossover(close, 5))\nplot(crossunder(close, 5))\nplot(pivot_high(close, 2, 1))\nplot(pivot_low(close, 1, 1))", &b);
    assert_eq!((&v[0], &v[1]), (&vec![0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0], &vec![0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0]));
    let found = |v: &Vec<f64>| v.iter().enumerate().filter(|x| !x.1.is_nan()).map(|x| (x.0, *x.1)).collect::<Vec<_>>();
    assert_eq!((found(&v[2]), found(&v[3])), (vec![(4, 8.0)], vec![(2, 3.0), (6, 4.0)]));
}

#[test]
fn days_and_times() {
    let b = walk(60);
    let v = plots("plot(new_day)\nplot(hour)\nplot(weekday)\nplot(year)\nplot(month_day)\nplot(day_sum(1))\nplot(in_time(22:00, 02:00))\nplot(new_week)\nplot(last_day_close())", &b);
    assert_eq!(v[0].iter().sum::<f64>(), 3.0);
    assert_eq!((v[1][25], v[2][0], v[2][25], v[3][30], v[4][49], v[5][30]), (1.0, 4.0, 5.0, 1970.0, 3.0, 7.0));
    assert_eq!((v[6][21], v[6][22], v[6][25], v[6][26]), (0.0, 1.0, 1.0, 0.0));
    assert_eq!((v[8][24], v[8][47], v[8][48]), (b[23].c as f64, b[23].c as f64, b[47].c as f64));
}

#[test]
fn settings_have_the_kind_of_their_first_value() {
    let mut s = study("n = input(\"Length\", 3, 1, 50)\nf = input(\"Factor\", 1.5)\nb = input(\"On\", true)\nc = input(\"Color\", green)\nt = input(\"From\", 09:30)\nk = input(\"Kind\", \"Two\", \"One;Two;Three\")\ntx = input(\"Text\", \"abc\")\np = input(\"Price\", high)\na = input.average(\"Type\", \"Simple\")\nd = input.date(\"Day\")\no = input.chart(\"Chart\")\ns = input.study(\"Based On\")\nplot(k == \"two\" ? n * f : 0)\nplot(average(p, n, a))\nstatus(tx + k)");
    let i = s.inputs();
    assert_eq!(i.iter().map(|i| i.kind).collect::<Vec<_>>(), [AF_INPUT_INT, AF_INPUT_FLOAT, AF_INPUT_BOOL, AF_INPUT_COLOR, AF_INPUT_TIME, AF_INPUT_LIST, AF_INPUT_TEXT, AF_INPUT_LIST, AF_INPUT_LIST, AF_INPUT_DATE, AF_INPUT_CHART, AF_INPUT_STUDY, AF_INPUT_SUBGRAPH]);
    assert_eq!((i[0].min, i[0].max, i[4].value, i[5].value, i[5].choices.len(), i[7].value, i[8].value), (1.0, 50.0, 34_200.0, 1.0, 3, 1.0, 2.0));
    let b = walk(10);
    s.calc(&b, 1.0, true);
    let high: f64 = b[7..].iter().map(|b| b.h as f64).sum::<f64>() / 3.0;
    assert_eq!((s.output(0)[9], s.output(1)[9], s.draws()[0].text.as_str()), (4.5, high, "abcTwo"));
    for (k, v) in [(0, 5.0), (5, 0.0), (7, 3.0)] { s.set_input(k, v); }
    s.calc(&b, 1.0, true);
    assert_eq!((s.output(0)[9], s.output(1)[9]), (0.0, b[5..].iter().map(|b| b.c as f64).sum::<f64>() / 5.0));
}

#[test]
fn plots_take_colors_styles_and_marks() {
    let mut s = study("indicator(\"X\", below)\nplot(close, \"A\", color = close > close[1] ? #112233 : #445566, width = 3, style = stair_step, pattern = dot)\nplot(close, \"B\", color = rgb(close, 0, 0))\nmark(close > 6, low, \"M\", style = arrow_down)\nbar_color(close > 6 ? red : na)\nfill(high, low, \"F\", green, red)");
    let g = s.subgraphs();
    assert_eq!((g[0].name.as_str(), g[0].style, g[0].color, g[0].color2, g[0].width, g[0].line_style), ("A", 6, 0x112233, 0x445566, 3, 2));
    assert_eq!((g[2].style, g[2].color, g[3].style, g[4].style, g[5].style), (AF_DRAW_ARROW_DOWN, 0xff4d73, AF_DRAW_COLOR_BAR, AF_DRAW_FILL_TOP, AF_DRAW_FILL_BOTTOM));
    assert_eq!(s.decl_flags(), AF_DECL_SEPARATE_PANE);
    s.calc(&flat(&[5, 7, 6]), 1.0, true);
    assert_eq!(s.colors(0), [1, 0, 1]);
    assert_eq!(s.colors(1), [0xff050000, 0xff070000, 0xff060000]);
    assert!(s.output(2)[0].is_nan() && s.output(2)[1] == 7.0 && s.output(3)[2].is_nan());
    assert_eq!(s.colors(3)[1], 0xffff4d73);
}

#[test]
fn drawings_go_when_their_condition_does() {
    let mut s = study("if close > 6 { label(close, \"C \" + price_text(close), red) }\nif last_bar { line(2, low, 0, high, blue, 2, extend = true) }\nif close == 9 { status(\"nine\") }");
    let mut b = flat(&[5, 7, 9]);
    s.calc(&b, 1.0, true);
    let kinds = |s: &StudyInstance| s.draws().iter().map(|d| (d.kind, d.bar.0, d.text.clone())).collect::<Vec<_>>();
    assert_eq!(kinds(&s), [(AF_TEXT, 1, "C 7".into()), (AF_TEXT, 2, "C 9".into()), (AF_RAY, 0, String::new()), (AF_TEXT_FIXED, 2, "nine".into())]);
    b[2].c = 4;
    s.calc(&b, 1.0, false);
    let k = kinds(&s);
    assert_eq!(k.iter().filter(|d| d.0 == AF_TEXT).count(), 1);
    assert!(k.iter().filter(|d| d.0 == AF_TEXT_FIXED).all(|d| d.2.is_empty()));
    b.push(bar(3, 4, 4, 4, 4, 10));
    s.calc(&b, 1.0, false);
    assert_eq!(kinds(&s).iter().filter(|d| d.0 == AF_RAY).map(|d| d.1).collect::<Vec<_>>(), [1]);
}

#[test]
fn series_inside_of_texts_have_no_holes() {
    let b = flat(&[1, 2, 4, 7, 11]);
    let mut s = study("status(\"S \" + text(sum(change(close), 3), 0) + (last_bar ? \" E \" + text(ema(close * 2, 3), 2) : \"\"))\nplot(ema(close * 2, 3))");
    s.calc(&b, 1.0, true);
    assert_eq!(s.draws()[0].text, format!("S 9 E {:.2}", s.output(0)[4]));
}

#[derive(Default)]
struct Market {
    pos: f64,
    sent: RefCell<Vec<AfOrder>>,
    other: Vec<f64>,
    vap: Vec<AfLevel>,
}
impl HostData for Market {
    fn position(&self) -> Option<AfPosition> {
        Some(AfPosition { qty: self.pos, order_qty: 4.0, ..Default::default() })
    }
    fn order(&self, o: AfOrder) -> bool {
        self.sent.borrow_mut().push(o);
        true
    }
    fn chart(&self, chart: i32, id: i32, what: i32) -> Option<&[f64]> {
        (matches!(chart, 0 | 2) && (id, what) == (0, 3) || (chart, id, what) == (2, 7, 100)).then_some(&self.other[..])
    }
    fn study(&self, id: i32, sg: usize) -> Option<&[f64]> {
        (id == 9 && sg == 1).then_some(&self.other[..])
    }
    fn vap(&self, _bar: usize) -> &[AfLevel] {
        &self.vap
    }
}
fn step(s: &mut StudyInstance, b: &[Bar], m: &Market, full: bool) {
    let (day, time): (Vec<i32>, Vec<i32>) = b.iter().map(|b| ((b.ts / (24 * HOUR)) as i32, (b.ts % (24 * HOUR) / 1_000_000_000) as i32)).unzip();
    s.calc_with(&CalcIn { bars: b, day: &day, time: &time, tick: 1.0, unit: 1.0, point: 1.0, secs: 3600, chart: 1, data: Some(m), ..Default::default() }, full);
    assert_eq!(s.failed, None);
}

#[test]
fn alerts_and_orders_come_once_a_bar_and_only_live() {
    let m = Market::default();
    let mut s = study("alert(close > 6, \"above \" + text(close), 3)\nif close > 6 {\n  if position < 0 { close_position() }\n  buy(2, loss = 5)\n  sell(limit = close + 1)\n}");
    let mut b = flat(&[7, 8, 9]);
    step(&mut s, &b, &m, true);
    step(&mut s, &b, &m, false);
    assert!(s.take_alerts().is_empty() && m.sent.borrow().is_empty());
    b.push(bar(3, 5, 5, 5, 5, 1));
    step(&mut s, &b, &m, false);
    assert!(s.take_alerts().is_empty());
    for c in [7, 6, 8] { b[3].c = c; step(&mut s, &b, &m, false); }
    assert_eq!(s.take_alerts(), [("above 7".to_string(), 3)]);
    let sent = m.sent.borrow();
    assert_eq!(sent[..], [AfOrder { qty: 2.0, stop: 5.0, ..Default::default() }, AfOrder { kind: 1, qty: -4.0, price: 8.0, limit: 8.0, ..Default::default() }]);
}

#[test]
fn other_charts_studies_and_volume_at_price() {
    let l = |px, bid, ask| AfLevel { px, bid, ask, trades: 1 };
    let m = Market { other: vec![1.0, 2.0, 4.0], vap: vec![l(5, 1, 2), l(6, 3, 4)], ..Default::default() };
    let mut s = study("n = input.chart(\"Chart\")\nplot(chart(n, close))\nplot(change(chart(2, close)))\nplot(study(9, 2)[1])\nplot(chart_study(2, 7, 1))\nplot(poc)\nplot(ask_volume_at(5) + volume_at(6))\ns = 0\nfor k = 0 to levels() - 1 { s += level_price(k) * level_bid(k) }\nplot(s)\nplot(study(1, 1))");
    s.set_input(0, 2.0);
    step(&mut s, &flat(&[5, 6, 7]), &m, true);
    let v: Vec<f64> = (0..7).map(|k| s.output(k)[2]).collect();
    assert_eq!(v, [4.0, 2.0, 2.0, 4.0, 6.0, 9.0, 23.0]);
    assert!(s.output(7)[2].is_nan());
}

#[test]
fn mistakes_name_their_line_and_what_to_do() {
    for (src, line, part) in [
        ("a = close\nplot(clse)", 2, "Did you mean close?"),
        ("plot(sna(close, 5))", 1, "Did you mean sma?"),
        ("total = total + volume\nplot(total)", 1, "var total = 0"),
        ("n += 1\nplot(n)", 1, "var n = 0"),
        ("plot(sma(close))", 1, "n is missing: write sma(x, n)"),
        ("plot(sma(close, 5, 6))", 1, "too many values"),
        ("plot(close, colour = red)", 1, "It has: value, name, color"),
        ("if close > open {\n plot(ema(close, 5))\n}", 2, "before the if"),
        ("if close > open {\n x = rsi(close, 5)\n}\nplot(x)", 2, "before the if"),
        ("for k = 0 to 3 { plot(k) }", 1, "loop"),
        ("close = 5", 1, "word of the language"),
        ("n = input(\"N\", 5)\nn = 6\nplot(n)", 2, "is a setting"),
        ("if close = open { plot(close) }", 1, "=="),
        ("plot(1 < close < 3)", 1, "joined with and"),
        ("plot(close", 1, "expected"),
        ("if close > 1 {\nplot(close)", 1, "has no }"),
        ("sma(close, 5)", 1, "is not used"),
        ("close + 1", 1, "is not used"),
        ("plot(\"a\")", 1, "not a text"),
        ("alert(close > 1, \"x)", 1, "not closed"),
        ("k = input(\"K\", \"A\", \"A;B\")\nplot(k == \"C\")", 2, "It has: A, B"),
        ("function f(x) { return f(x) }\nplot(f(1))", 1, "uses itself"),
        ("function sma(x) { return x }", 1, "word of the language"),
        ("break\nplot(close)", 1, "inside of a loop"),
        ("x = input(\"N\", 500, 1, 100)\nplot(x)", 1, "not between"),
        ("x = close", 1, "shows nothing yet"),
        ("plot(close, style = wavy)", 1, "no style wavy"),
        ("// only\n\nx = @", 3, "no meaning"),
    ] {
        let (at, text) = wrong(src);
        assert!(at == line && text.contains(part), "{src}\n-> line {at}: {text}");
    }
    assert!(wrong(&format!("plot({}1", "(".repeat(5000))).1.contains("too many"));
}

#[test]
fn what_cannot_work_is_told() {
    assert!(wrong("function f(close) { return close }\nplot(f(1))").1.contains("close is a word"));
    assert!(wrong("function f(x) {\n if x > 5 { return 0 }\n return ema(close, 3)\n}\nplot(f(close))").1.contains("needs every bar"));
    assert!(wrong(&format!("plot(close{})", " + 1".repeat(5000))).1.contains("too long"));
    assert!(wrong(&format!("plot(close{})", "[0]".repeat(5000))).1.contains("too long"));
    let mut s = String::from("function f0(x) { return x }\n");
    for k in 1..25 { s += &format!("function f{k}(x) {{ return f{0}(x) + f{0}(x) }}\n", k - 1); }
    assert!(wrong(&format!("{s}plot(f24(1))")).1.contains("too"));
    assert_eq!(last("function f(x) {\n if x > 5 { return 0 }\n return x\n}", "f(close)", &flat(&[3])), 3.0);
}

#[test]
fn loops_without_an_end_are_stopped() {
    let mut s = study("x = 1\nwhile x > 0 {\n  x += 1\n}\nplot(x)");
    s.calc(&flat(&[1, 2]), 1.0, true);
    assert_eq!(s.failed.as_deref(), Some("line 2: this loop does not end"));
}

fn uses(how: &str) -> Vec<String> {
    const FILL: [(&str, &str); 36] = [("x", "close"), ("y", "open"), ("a", "close"), ("b", "open"), ("n", "5"), ("k", "0"), ("cond", "close > open"), ("price", "close"), ("left", "2"), ("right", "2"), ("fast", "3"), ("slow", "6"), ("ahead", "1"), ("digits", "1"), ("type", "0"), ("amount", "0.5"), ("id", "1"), ("subgraph", "1"),
        ("number", "1"), ("value", "close"), ("color", "red"), ("color2", "blue"), ("width", "2"), ("bars1", "3"), ("price1", "low"), ("bars2", "0"), ("price2", "high"), ("sound", "1"), ("quantity", "1"), ("from", "09:30"), ("until", "11:00"), ("place", "below"), ("min", "1"), ("max", "50"), ("r", "1"), ("g", "2")];
    let (mut parts, mut deep, mut quoted) = (vec![String::new()], 0, false);
    for c in how.replace(", ...", "").chars() {
        if c == '"' { quoted ^= true; }
        if !quoted { deep += (c == '(') as i32 - (c == ')') as i32; }
        if c == ',' && deep == 0 && !quoted { parts.push(String::new()); } else { parts.last_mut().unwrap().push(c); }
    }
    parts.iter().map(|p| {
        let (mut e, mut w, mut quoted) = (String::new(), String::new(), false);
        for c in p.trim().chars().chain([' ']) {
            if !quoted && (c.is_ascii_alphanumeric() || c == '_' || c == '.') { w.push(c); continue; }
            if !w.is_empty() {
                let head = e.is_empty() && p.contains('(');
                e += if head { &w } else { FILL.iter().find(|f| f.0 == w).map_or(w.as_str(), |f| f.1) };
                w.clear();
            }
            if c == '"' { quoted ^= true; }
            e.push(c);
        }
        e.trim().to_string()
    }).collect()
}
#[test]
fn every_word_of_the_help_works() {
    let b = walk(40);
    let m = Market { other: vec![1.0; 40], vap: vec![AfLevel { px: 1000, bid: 1, ask: 1, trades: 1 }], ..Default::default() };
    let mut tried = 0;
    for g in help().iter().skip(1) {
        for (how, doc) in &g.words {
            assert!(!doc.is_empty() && !names(how).is_empty(), "{how}");
            for e in uses(how) {
                let is = |v: &[&str]| v.iter().any(|w| e.starts_with(&format!("{w}(")));
                let src = if e.starts_with("input") { format!("q = {e}\nplot(close)") }
                    else if e == "symbol" || is(&["text", "price_text", "time_text"]) { format!("status({e})") }
                    else if is(&["plot", "hline", "mark", "fill", "bar_color", "background", "label", "line", "box", "status", "alert", "log", "buy", "sell", "close_position", "cancel_orders"]) { format!("{e}\nplot(close)") }
                    else { format!("plot({e})") };
                step(&mut study(&src), &b, &m, true);
                tried += 1;
            }
        }
    }
    assert!(tried > 150, "{tried}");
}

#[test]
fn samples_work_and_new_bars_give_the_same_as_all_at_once() {
    let b = walk(400);
    let m = Market { other: (0..400).map(|i| 50.0 + (i as f64 * 0.3).sin()).collect(), vap: vec![AfLevel { px: 1000, bid: 300, ask: 400, trades: 1 }], ..Default::default() };
    let s = samples();
    assert!(s.len() >= 11);
    let more = "plot(cci(close, 9))\nplot(mfi(7))\nplot(adx(5))\nplot(tema(close, 5) - dema(close, 5))\nplot(vwma(close, 4))\nplot(macd(close, 3, 9))\nplot(percent_rank(volume, 20))\nplot(value_when(rising(close, 2), low, 1))\nplot(bars_since(new_day))\nplot(day_high() - day_low() + day_open())\nplot(last_day_high() - last_day_low())\nplot(roc(close, 3) + zscore(close, 8))";
    for (name, src) in s.into_iter().chain([("more", more)]) {
        let new = || {
            let mut s = study(src);
            if name == "Opening Range" { s.set_input(0, 9.0 * 3600.0); s.set_input(1, 11.0 * 3600.0); }
            s
        };
        let (mut full, mut inc) = (new(), new());
        step(&mut full, &b, &m, true);
        step(&mut inc, &b[..200], &m, true);
        for n in 201..=400 {
            let mut part = b[..n].to_vec();
            part[n - 1].c = part[n - 1].o;
            step(&mut inc, &part, &m, false);
            step(&mut inc, &b[..n], &m, false);
        }
        for k in 0..full.subgraphs().len() {
            for i in 0..400 {
                let (x, y) = (full.output(k)[i], inc.output(k)[i]);
                assert!(x == y || x.is_nan() && y.is_nan() || (x - y).abs() < 1e-9 * x.abs().max(1.0), "{name}, plot {k}, bar {i}: {x} and {y}");
                assert_eq!(full.colors(k).get(i).unwrap_or(&0), inc.colors(k).get(i).unwrap_or(&0), "{name}, plot {k}, bar {i}");
            }
            assert!(name == "Order Book Balance" || full.output(k).iter().any(|v| v.is_finite()), "{name}: plot {k} is empty");
        }
        let drawn = |s: &StudyInstance| s.draws().iter().filter(|d| d.kind != AF_TEXT_FIXED).count();
        assert_eq!(drawn(&full), drawn(&inc), "{name}");
    }
}

#[test]
fn an_indicator_over_many_bars_is_quick() {
    let b = walk(50_000);
    let t = std::time::Instant::now();
    let mut s = study(samples().iter().find(|s| s.0 == "RSI With Alerts").unwrap().1);
    s.calc(&b, 1.0, true);
    let all = t.elapsed();
    let t = std::time::Instant::now();
    for _ in 0..100 { s.calc(&b, 1.0, false); }
    println!("50000 bars {:?}, one more trade {:?}", all, t.elapsed() / 100);
    assert!(all.as_secs() < 5 && s.failed.is_none());
}
