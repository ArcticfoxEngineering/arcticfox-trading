use crate::dlg::{strip, Dlg};
use crate::model::write_safe;
use crate::App;
use af_script::{compile, help, names, parse::Fault, samples, tints, Group, Tint};
use af_ui::gfx::lerp;
use af_ui::ui::Code;
use af_ui::{col, rect, seen, sys, Align, Hwnd, Rect, Rgb, Row, Ui};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

#[derive(Clone, PartialEq, Debug)]
enum Open {
    Script(Option<PathBuf>),
    Source(PathBuf, PathBuf),
}
#[derive(Clone, PartialEq, Debug)]
enum Entry {
    Head(&'static str),
    Script(PathBuf),
    Project(PathBuf),
    File(PathBuf, PathBuf),
    Sample(usize),
}
enum Ask {
    Name(usize, String),
    Leave(Entry),
    Delete(PathBuf),
}
pub struct CodeUi {
    open: Open,
    name: String,
    code: Code,
    disk: String,
    fault: Option<Fault>,
    list: Vec<Entry>,
    word: Option<usize>,
    search: String,
    find: String,
    ask: Option<Ask>,
    tell: String,
    bad: bool,
    job: Option<(Receiver<Result<String, String>>, std::time::Instant)>,
    offer: Option<usize>,
    pub want: Option<PathBuf>,
    pub go: bool,
    fresh: bool,
    titled: String,
}

fn stem(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}
fn fits(n: &str) -> bool {
    let n = n.trim();
    !n.is_empty() && n.len() <= 60 && !n.starts_with('.') && !n.ends_with('.') && n.chars().all(|c| c.is_alphanumeric() || " -_.()+&%".contains(c))
}
fn first(name: &str) -> String {
    format!("// What the indicator shows, in a sentence for yourself.\nindicator(\"{name}\", over)\n\nlength = input(\"Length\", 20, 1, 1000)\n\nma = sma(close, length)\nplot(ma, \"Average\", yellow, 2)\n")
}
fn files(dir: &Path, ends: &[&str]) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| ends.iter().any(|e| x.eq_ignore_ascii_case(e)))).collect();
    v.sort_by_key(|p| stem(p).to_lowercase());
    v
}
fn entry(p: PathBuf) -> Entry {
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("afi")) { return Entry::Script(p); }
    let project = p.parent().and_then(Path::parent).unwrap_or(Path::new("")).to_path_buf();
    Entry::File(project, p)
}
fn entries(root: &Path) -> Vec<Entry> {
    let dir = root.join("Indicators");
    let mut v = vec![Entry::Head("My Indicators")];
    v.extend(files(&dir, &["afi"]).into_iter().map(Entry::Script));
    let mut p: Vec<PathBuf> = std::fs::read_dir(dir.join("Source")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("arcticfox.toml").exists()).collect();
    p.sort();
    if !p.is_empty() { v.push(Entry::Head("DLL Projects")); }
    for p in p {
        v.push(Entry::Project(p.clone()));
        v.extend(files(&p.join("src"), &["rs", "cpp", "h", "hpp"]).into_iter().map(|f| Entry::File(p.clone(), f)));
    }
    v.push(Entry::Head("Examples"));
    v.extend((0..samples().len()).map(Entry::Sample));
    v
}
fn sdk(cpp: bool) -> Vec<Group> {
    let (text, class, mark) = if cpp { (include_str!("../../../sdk/include/arcticfox/study.hpp"), "class Ctx", "// ") } else { (include_str!("../../af-sdk/src/lib.rs"), "impl<'a> Ctx<'a>", "/// ") };
    let from = text.find(class).unwrap_or(0);
    let body = &text[from..];
    let body: &'static str = &body[..body.find(if cpp { "private:" } else { "\n}\n" }).unwrap_or(body.len())];
    let mut g = vec![Group { name: "Functions of sc", words: vec![] }];
    let mut doc: Option<(usize, usize)> = None;
    let at = |s: &str| s.as_ptr() as usize - body.as_ptr() as usize;
    for l in body.lines().map(str::trim) {
        if l.starts_with(mark) { doc = Some((doc.map_or(at(l), |d| d.0), at(l) + l.len())); continue; }
        let f = if cpp { l.contains('(') && l.contains('{') && !l.starts_with("explicit") && !l.starts_with("if") && !l.starts_with("return") } else { l.starts_with("pub fn ") };
        if f {
            let how = l.trim_start_matches("pub fn ").split(" {").next().unwrap_or(l);
            g[0].words.push((how, doc.map_or("", |d| &body[d.0..d.1])));
        }
        doc = None;
    }
    if !cpp {
        let t: &'static str = include_str!("../../af-sdk/src/ta.rs");
        g.push(Group { name: "Calculations (ta::)", words: t.lines().filter_map(|l| l.strip_prefix("pub fn ")).map(|l| (l.split(" {").next().unwrap_or(l), "Works out one bar, i, of the array inp; out keeps the results of the bars before it.")).collect() });
    }
    g
}
fn found(groups: Vec<Group>, search: &str) -> Vec<(bool, &'static str, &'static str)> {
    let w: Vec<String> = search.to_lowercase().split_whitespace().map(String::from).collect();
    let mut v = vec![];
    for g in groups {
        let hit: Vec<_> = g.words.iter().filter(|(a, b)| { let t = format!("{a} {b} {}", g.name).to_lowercase(); w.iter().all(|w| t.contains(w.as_str())) }).map(|(a, b)| (false, *a, *b)).collect();
        if !hit.is_empty() { v.push((true, g.name, "")); v.extend(hit); }
    }
    v
}
fn about(line: &str, at: usize) -> Option<(&'static str, &'static str)> {
    let c: Vec<char> = line.chars().collect();
    let is = |c: &char| c.is_alphanumeric() || *c == '_' || *c == '.';
    let at = at.min(c.len());
    let (a, b) = (at - c[..at].iter().rev().take_while(|c| is(c)).count(), at + c[at..].iter().take_while(|c| is(c)).count());
    let w: String = if a < b { c[a..b].iter().collect() } else { String::new() };
    let find = |w: &str| help().into_iter().skip(1).flat_map(|g| g.words).find(|x| names(x.0).iter().any(|n| n == w));
    find(&w).or_else(|| {
        let (mut deep, mut i) = (0, a);
        while i > 0 {
            i -= 1;
            match c[i] {
                ')' => deep += 1,
                '(' if deep > 0 => deep -= 1,
                '(' => { let n = c[..i].iter().rev().take_while(|c| is(c)).count(); return find(&c[i - n..i].iter().collect::<String>()); }
                _ => {}
            }
        }
        None
    })
}
fn offers(word: &str, text: &str) -> Vec<String> {
    if word.chars().count() < 2 || word.starts_with(|c: char| c.is_ascii_digit()) { return vec![]; }
    let mut v: Vec<String> = help().iter().skip(1).flat_map(|g| &g.words).flat_map(|w| names(w.0).into_iter().map(|n| if w.0.contains(&format!("{n}(")) { n + "(" } else { n })).collect();
    let own = text.lines().map(|l| l.split("//").next().unwrap_or("")).flat_map(|l| l.split(|c: char| !(c.is_alphanumeric() || c == '_')).map(String::from).collect::<Vec<_>>());
    v.extend(own);
    v.retain(|w| w.starts_with(word) && w.trim_end_matches('(') != word);
    v.sort_by_key(|w| (w.len(), w.clone()));
    v.dedup_by(|a, b| a.trim_end_matches('(') == b.trim_end_matches('('));
    v.truncate(7);
    v
}
fn shade(t: Tint, u: &af_ui::Theme) -> Rgb {
    match t {
        Tint::Remark => lerp(u.dim, u.field, 0.25),
        Tint::Text => seen(0xffe066, u.field),
        Tint::Number => seen(0xffab6b, u.field),
        Tint::Key => seen(0xc792ff, u.field),
        Tint::Word => seen(0x4fd6ff, u.field),
        Tint::Color(c) => seen(c, u.field),
    }
}
fn source(line: &str, u: &af_ui::Theme) -> Vec<(usize, usize, Rgb)> {
    const KEYS: [&str; 48] = ["fn", "let", "mut", "pub", "use", "mod", "struct", "enum", "impl", "trait", "if", "else", "for", "in", "while", "loop", "match", "return", "break", "continue", "const", "static", "as", "ref", "self", "true", "false", "int", "double", "float", "bool", "void", "auto", "char", "unsigned", "class", "namespace", "include", "define", "switch", "case", "default", "new", "delete", "using", "typedef", "template", "unsafe"];
    tints(line).into_iter().filter(|t| !matches!(t.2, Tint::Word | Tint::Key | Tint::Color(_))).map(|(a, b, t)| (a, b, shade(t, u))).chain({
        let c: Vec<char> = line.chars().collect();
        let (mut v, mut i) = (vec![], 0);
        while i < c.len() {
            let n = c[i..].iter().take_while(|c| c.is_alphanumeric() || **c == '_').count();
            if n > 0 && KEYS.contains(&c[i..i + n].iter().collect::<String>().as_str()) { v.push((i, i + n, shade(Tint::Key, u))); }
            i += n.max(1);
        }
        v
    }).collect::<Vec<_>>()
}

impl CodeUi {
    pub fn new(a: &App, p: Option<PathBuf>) -> CodeUi {
        let list = entries(&a.home);
        let mut c = CodeUi { open: Open::Script(None), name: String::new(), code: Code::new(""), disk: String::new(), fault: None, list, word: None, search: String::new(), find: String::new(), ask: None, tell: String::new(), bad: false, job: None, offer: None, want: None, go: false, fresh: true, titled: String::new() };
        let e = match p { Some(p) => entry(p), None => c.list.iter().find(|e| matches!(e, Entry::Script(_) | Entry::Sample(_))).cloned().unwrap_or(Entry::Sample(0)) };
        c.show(e);
        c
    }
    pub fn title(&self) -> String {
        format!("Indicator Editor - {}{}", self.name, if self.changed() { " *" } else { "" })
    }
    pub fn file(&self) -> &str {
        &self.name
    }
    pub fn changed(&self) -> bool {
        self.code.text() != self.disk
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    fn script(&self) -> bool {
        matches!(self.open, Open::Script(_))
    }
    fn show(&mut self, e: Entry) {
        let (open, name, text) = match e {
            Entry::Head(_) => return,
            Entry::Sample(k) => { let s = samples()[k]; (Open::Script(None), s.0.to_string(), Ok(s.1.to_string())) }
            Entry::Script(p) => { let t = std::fs::read_to_string(&p); (Open::Script(Some(p.clone())), stem(&p), t) }
            Entry::Project(d) => { let Some(f) = files(&d.join("src"), &["rs", "cpp"]).into_iter().next() else { return }; return self.show(Entry::File(d, f)); }
            Entry::File(d, f) => { let t = std::fs::read_to_string(&f); let n = f.file_name().unwrap_or_default().to_string_lossy().into_owned(); (Open::Source(d, f), n, t) }
        };
        match text {
            Err(e) => (self.tell, self.bad) = (format!("{name} cannot be read: {e}"), true),
            Ok(t) => {
                self.code = Code::new(&t);
                self.disk = self.code.text();
                (self.open, self.name, self.offer) = (open, name, None);
                (self.tell, self.bad) = (String::new(), false);
                self.check();
            }
        }
    }
    fn check(&mut self) {
        self.fault = if self.script() { compile(&self.code.text(), &self.name).err() } else { None };
    }
    pub fn save(&mut self, a: &mut App) -> Result<(), String> {
        let dir = a.home.join("Indicators");
        let p = match &self.open {
            Open::Source(_, f) => f.clone(),
            Open::Script(_) => {
                if !fits(&self.name) { return Err("Give the indicator a name of letters, digits and spaces first".into()); }
                dir.join(format!("{}.afi", self.name.trim()))
            }
        };
        if let Open::Script(at) = &self.open { if at.as_ref() != Some(&p) && p.exists() { return Err(format!("There is an indicator {} already: choose another name", self.name.trim())); } }
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let t = self.code.text();
        let plain = |t: &str| t.replace('\r', "").replace('\t', "    ");
        if let Ok(now) = std::fs::read_to_string(&p) { if plain(&now) != plain(&self.disk) {
            self.disk = now;
            return Err("Another program changed this file since it was opened. Save again to overwrite it, or open it again to see the change".into());
        } }
        write_safe(&p, &t).map_err(|e| format!("{} could not be saved: {e}", p.display()))?;
        self.disk = t;
        if self.script() { self.open = Open::Script(Some(p)); a.lib_scan(); }
        self.list = entries(&a.home);
        Ok(())
    }
    fn id(&self, a: &App) -> Option<String> {
        match &self.open {
            Open::Script(p) => Some(format!("own.{}", stem(p.as_ref()?))),
            Open::Source(d, _) => a.lib.of(&a.home.join("Indicators").join(format!("{}_64.dll", d.file_name()?.to_string_lossy()))).into_iter().next(),
        }
    }
    fn create(&mut self, a: &mut App, kind: usize, name: &str) -> Result<(), String> {
        let name = name.trim();
        let dir = a.home.join("Indicators");
        if kind == 0 {
            if !fits(name) { return Err("A name has letters, digits and spaces".into()); }
            let p = dir.join(format!("{name}.afi"));
            if p.exists() { return Err(format!("There is an indicator {name} already")); }
            std::fs::create_dir_all(&dir).and_then(|_| write_safe(&p, &first(name))).map_err(|e| e.to_string())?;
            a.lib_scan();
            self.list = entries(&a.home);
            self.show(Entry::Script(p));
        } else {
            let src = dir.join("Source");
            std::fs::create_dir_all(&src).map_err(|e| e.to_string())?;
            let d = af_cli::create(if kind == 1 { "rust" } else { "cpp" }, name, &src)?;
            self.list = entries(&a.home);
            self.show(Entry::Project(d));
        }
        Ok(())
    }
    fn build(&mut self, a: &mut App) {
        let Open::Source(d, _) = &self.open else { return };
        let (d, out) = (d.clone(), a.home.join("Indicators"));
        if self.changed() { if let Err(e) = self.save(a) { (self.tell, self.bad) = (e, true); return; } }
        let (tx, rx) = channel();
        std::thread::spawn(move || { let _ = tx.send(af_cli::build(&d, true, &out)); });
        self.job = Some((rx, std::time::Instant::now()));
    }
    fn say(&mut self, r: Result<String, String>) {
        (self.tell, self.bad) = match r { Ok(s) => (s, false), Err(e) => (e, true) };
    }

    pub fn run(&mut self, u: &mut Ui, a: &mut App) -> bool {
        if let Some(p) = self.want.take() { let e = entry(p); if self.changed() { self.ask = Some(Ask::Leave(e)); } else { self.show(e); } }
        if std::mem::take(&mut self.go) {
            if self.script() {
                match self.list.iter().find(|e| matches!(e, Entry::Project(_))).cloned() {
                    None => self.say(Err("There is no DLL project yet: make one with the buttons for a new indicator in Rust or C++".into())),
                    Some(e) if self.changed() => self.ask = Some(Ask::Leave(e)),
                    Some(e) => self.show(e),
                }
            }
            if !self.script() && self.job.is_none() { self.build(a); }
        }
        if let Some((rx, _)) = &self.job {
            if let Ok(r) = rx.try_recv() {
                self.job = None;
                a.lib_scan();
                self.say(r.map(|s| format!("Built and {s}")));
            }
        }
        let gap = u.px(8);
        let mut r = u.c.bounds().inset(u.px(12));
        let mut l = r.left(u.px(212));
        r.left(gap);
        let mut h = r.right(u.px(300));
        r.right(gap);
        self.left(u, a, &mut l);
        self.right(u, &mut h);
        let line = u.px(29);
        let mut bar = r.top(line);
        r.top(gap);
        let ctrl = |u: &Ui, k: u16| u.inp().keys.iter().any(|x| x.0 == k && x.1.ctrl);
        let (save, find) = (ctrl(u, 0x53), ctrl(u, 0x46));
        let id_find = u.id("find");
        let id_code = u.id("code");
        let mut f = bar.right(u.px(190));
        bar.right(u.px(10));
        u.dim(f.left(u.px(34)), "Find");
        u.edit(id_find, f, &mut self.find);
        if find { u.focus(id_find); }
        if u.m.focus == id_find && u.key(13) || u.key(0x72) { let t = self.find.clone(); self.code.find(&t); u.again(); }
        let script = self.script();
        let hits = if script {
            u.dim(bar.left(u.px(42)), "Name");
            let id = u.id("name");
            u.edit(id, bar.left(u.px(220)), &mut self.name);
            bar.left(u.px(10));
            strip(u, bar, &[("Save", true), ("Add to Chart", a.active().is_some())])
        } else {
            let n = self.name.clone();
            let f = u.bold();
            let c = u.t.text;
            u.c.text_in(bar.left(u.px(150)), &n, f, c, Align::Left);
            strip(u, bar, &[("Save", true), ("Build", self.job.is_none()), ("Add to Chart", a.active().is_some() && self.id(a).is_some())])
        };
        let hit = match (hits, script) { (Some(0), _) => 1, (Some(1), true) | (Some(2), false) => 2, (Some(1), false) => 3, _ if save => 1, _ if u.key(0x76) && !script => 3, _ => 0 };
        match hit {
            1 => { let r = self.save(a); self.say(r.map(|_| "Saved".into())); }
            2 => {
                let r = if self.changed() || self.open == Open::Script(None) { self.save(a) } else { Ok(()) };
                let r = r.and_then(|_| match (self.id(a), a.active()) {
                    (Some(id), Some(k)) => a.add_study(k, &id).map(|n| format!("Added to {} as ID:{n}", a.charts.get(&k).map_or(String::new(), |c| c.title()))).ok_or_else(|| "The indicator is not there".to_string()),
                    _ => Err("Open a chart first".into()),
                });
                self.say(r);
            }
            3 => self.build(a),
            _ => {}
        }
        if hit > 0 { u.again(); }
        if self.ask.is_some() {
            let q = r.top(line);
            r.top(gap);
            self.question(u, a, q);
        }
        let tall = !self.bad || self.tell.lines().count() < 4;
        let mut low = r.bottom(if tall { u.px(66) } else { u.px(190) });
        r.bottom(gap);
        self.told(u, a, &mut low);
        if std::mem::take(&mut self.fresh) { u.focus_end(id_code); }
        let on = u.m.focus == id_code;
        let words = if self.offer.is_some() && on && script { offers(&self.code.word(), &self.code.text()) } else { vec![] };
        let mut done = false;
        if let (Some(k), false) = (self.offer, words.is_empty()) {
            let n = words.len();
            if u.eat(0x28) { self.offer = Some((k + 1) % n); }
            if u.eat(0x26) { self.offer = Some((k + n - 1) % n); }
            if u.eat(0x1b) { self.offer = None; }
            if u.eat(9) { self.code.complete(&words[k.min(n - 1)]); self.offer = None; done = true; }
        }
        let typed = u.inp().chars.iter().any(|c| c.is_alphanumeric() || *c == '_') || u.key(8) && self.offer.is_some();
        let other = u.inp().press || !u.inp().keys.is_empty() && !typed;
        let t = u.t;
        let marks: Vec<(usize, Rgb)> = self.fault.iter().map(|f| (f.at.0 - 1, t.down)).collect();
        let paint = |s: &str| if script { tints(s).into_iter().map(|(a, b, k)| (a, b, shade(k, &t))).collect() } else { source(s, &t) };
        let (changed, caret) = u.code(id_code, r, &mut self.code, &paint, &marks);
        if changed || done {
            self.tell.clear();
            self.check();
            u.again();
        }
        if on && typed && changed { self.offer = Some(0); } else if other { self.offer = None; }
        if self.offer.is_some() && !words.is_empty() && !done { offer(u, &words, self.offer.unwrap_or(0), caret, r); }
        let title = self.title();
        if title != self.titled { sys::set_title(u.w, &title); self.titled = title; }
        true
    }
    fn left(&mut self, u: &mut Ui, a: &mut App, l: &mut Rect) {
        let (line, gap) = (u.px(29), u.px(8));
        let mut bar = l.top(line);
        l.top(gap);
        let q = bar.left(u.px(70));
        u.c.round(q, u.px(4), Some(lerp(u.t.panel, u.t.accent2, 0.35)), Some(u.t.accent2));
        let kinds = ["Indicator", "DLL Project in Rust", "DLL Project in C++"].map(String::from);
        if let Some(k) = u.menu(q, "New", &kinds) { self.ask = Some(Ask::Name(k, if k == 0 { "My Indicator".into() } else { "my_indicator".into() })); u.again(); }
        bar.left(gap);
        let mine = match &self.open { Open::Script(Some(p)) => Some(p.clone()), _ => None };
        match strip(u, bar, &[("Delete", mine.is_some()), ("Folder", true)]) {
            Some(0) => if let Some(p) = mine { self.ask = Some(Ask::Delete(p)); u.again(); },
            Some(_) => { let d = a.home.join("Indicators"); let _ = std::fs::create_dir_all(&d); sys::shell("open", &d.to_string_lossy(), ""); }
            None => {}
        }
        let now = match &self.open { Open::Script(Some(p)) => Some(Entry::Script(p.clone())), Open::Script(None) => samples().iter().position(|s| s.0 == self.name).map(Entry::Sample), Open::Source(d, f) => Some(Entry::File(d.clone(), f.clone())) };
        let mut sel = self.list.iter().position(|e| Some(e) == now.as_ref());
        let id = u.id("list");
        let (dim, list) = (u.t.dim, &self.list);
        let s = samples();
        let h = u.table(id, *l, &[col("", 190, Align::Left)], list.len(), &mut sel, &mut |i| {
            let (t, span) = match &list[i] {
                Entry::Head(n) => (n.to_string(), true),
                Entry::Script(p) => (format!("  {}", stem(p)), false),
                Entry::Project(p) => (format!("  {}", p.file_name().unwrap_or_default().to_string_lossy()), false),
                Entry::File(_, f) => (format!("      {}", f.file_name().unwrap_or_default().to_string_lossy()), false),
                Entry::Sample(k) => (format!("  {}", s[*k].0), false),
            };
            Row { cells: vec![t], span, fg: span.then_some(dim), ..Default::default() }
        });
        if let Some(e) = h.click.map(|i| self.list[i].clone()).filter(|e| !matches!(e, Entry::Head(_)) && Some(e) != now.as_ref()) {
            if self.changed() { self.ask = Some(Ask::Leave(e)); } else { self.show(e); }
            u.again();
        }
    }
    fn right(&mut self, u: &mut Ui, h: &mut Rect) {
        let (line, gap) = (u.px(29), u.px(8));
        let mut q = h.top(line);
        h.top(gap);
        u.dim(q.left(u.px(52)), "Words");
        let id = u.id("search");
        if u.edit(id, q, &mut self.search) { self.word = None; }
        let low = h.bottom(u.px(170));
        h.bottom(gap);
        let cpp = matches!(&self.open, Open::Source(_, f) if !f.extension().is_some_and(|x| x == "rs"));
        let v = found(if self.script() { help() } else { sdk(cpp) }, &self.search);
        let id = u.id("words");
        let accent = u.t.accent2;
        let hit = u.table(id, *h, &[col("", 280, Align::Left)], v.len(), &mut self.word, &mut |i| { let (head, a, _) = v[i]; Row { cells: vec![if head { a.into() } else { format!("  {a}") }], span: head, fg: head.then_some(accent), ..Default::default() } });
        if let Some((false, how, _)) = hit.dbl.and_then(|i| v.get(i)).copied() {
            let whole = help()[0].words.iter().any(|w| w.0 == how);
            let n = if self.script() { names(how).into_iter().next().unwrap_or_default() } else { how.split('(').next().unwrap_or("").rsplit([' ', '*', '&']).next().unwrap_or("").into() };
            self.code.insert(&if whole { how.to_string() } else if how.contains(&format!("{n}(")) { n + "(" } else { n });
            self.check();
            let id = u.id("code");
            u.focus_end(id);
            u.again();
        }
        let t = u.t;
        u.c.round(low, u.px(4), Some(t.field), Some(t.line));
        let mut q = low.inset(u.px(10));
        let at = self.code.place();
        let w = self.word.and_then(|i| v.get(i)).filter(|w| !w.0).map(|w| (w.1, w.2)).or_else(|| about(&self.code.line(), at.1).filter(|_| self.script()));
        if let Some((how, doc)) = w {
            let (b, f) = (u.bold(), u.font());
            let k = u.c.wrapped(q, how, b, seen(0x4fd6ff, t.field));
            q.top(k + u.px(4));
            let doc = doc.lines().map(|l| l.trim().trim_start_matches("///").trim_start_matches("//").trim()).collect::<Vec<_>>().join(" ");
            u.c.wrapped(q, &doc, f, t.text);
        } else {
            let f = u.font();
            u.c.wrapped(q, "Choose a word to read about it, double-click it to write it. Tab takes the word that is offered while typing.", f, t.dim);
        }
        if u.inp().press && u.over(rect(0, 0, h.x - gap, i32::MAX / 2)) { self.word = None; }
    }
    fn question(&mut self, u: &mut Ui, a: &mut App, mut q: Rect) {
        let t = u.t;
        u.c.fill_a(q, t.warn, 0.14);
        q.left(u.px(8));
        let esc = u.eat(0x1b);
        let Some(mut ask) = self.ask.take() else { return };
        let mut keep = !esc;
        match &mut ask {
            Ask::Name(kind, n) => {
                u.dim(q.left(u.px(120)), if *kind == 0 { "Name" } else { "Name of the DLL" });
                let id = u.id("new");
                if u.m.focus != id && !u.inp().press { u.focus(id); }
                u.edit(id, q.left(u.px(230)), n);
                q.left(u.px(8));
                let hit = strip(u, q, &[("Create", true), ("Cancel", true)]).or((u.m.focus == id && u.eat(13)).then_some(0));
                if hit == Some(0) {
                    if self.changed() { self.say(Err(format!("Save the changes to {} first, or undo them with Ctrl+Z", self.name))); } else {
                        let (kind, n) = (*kind, n.clone());
                        let r = self.create(a, kind, &n);
                        keep = r.is_err();
                        if keep { self.say(r.map(|_| String::new())); } else { let id = u.id("code"); u.focus_end(id); }
                    }
                } else if hit.is_some() { keep = false; }
                if hit.is_some() { u.again(); }
            }
            Ask::Leave(e) => {
                u.label(q.left(u.px(260)), &format!("Save the changes to {}?", self.name));
                match strip(u, q, &[("Save", true), ("Leave Them", true), ("Cancel", true)]) {
                    Some(0) => { let r = self.save(a); if r.is_ok() { self.show(e.clone()); } else { self.say(r.map(|_| String::new())); } keep = false; u.again(); }
                    Some(1) => { self.show(e.clone()); keep = false; u.again(); }
                    Some(_) => { keep = false; u.again(); }
                    None => {}
                }
            }
            Ask::Delete(p) => {
                u.label(q.left(u.px(260)), &format!("Delete the file of {}?", stem(p)));
                match strip(u, q, &[("Delete", true), ("Cancel", true)]) {
                    Some(0) => {
                        let r = std::fs::remove_file(&*p).map_err(|e| e.to_string());
                        a.lib_scan();
                        self.list = entries(&a.home);
                        if r.is_ok() { self.open = Open::Script(None); self.disk = self.code.text(); }
                        self.say(r.map(|_| "Deleted. The text is still here, and charts keep the indicator until they are opened again.".into()));
                        keep = false;
                        u.again();
                    }
                    Some(_) => { keep = false; u.again(); }
                    None => {}
                }
            }
        }
        if keep && self.ask.is_none() { self.ask = Some(ask); }
    }
    fn told(&mut self, u: &mut Ui, a: &App, low: &mut Rect) {
        let t = u.t;
        u.c.round(*low, u.px(4), Some(t.field), Some(t.line));
        let inner = low.inset(u.px(8));
        let id = self.id(a);
        let used: Vec<&crate::chart::Chart> = a.charts.values().filter(|c| c.studies.iter().any(|s| Some(&s.set.def) == id.as_ref())).collect();
        let fail = used.iter().find_map(|c| c.studies.iter().filter(|s| Some(&s.set.def) == id.as_ref()).find_map(|s| s.failed().map(|f| format!("On chart #{}: {f}", c.num))));
        let (text, color) = if let Some((_, t0)) = &self.job { (format!("Building... {} s", t0.elapsed().as_secs()), t.warn) }
            else if !self.tell.is_empty() && self.bad { (self.tell.clone(), t.down) }
            else if let Some(f) = &self.fault { (format!("Line {}: {}", f.at.0, f.text), t.down) }
            else if let Some(f) = fail { (f, t.down) }
            else {
                let on = if used.is_empty() { String::new() } else { format!("In use on chart {}.", used.iter().map(|c| format!("#{}", c.num)).collect::<Vec<_>>().join(", ")) };
                let state = if !self.tell.is_empty() { self.tell.clone() + "." } else if !self.script() { "F7 builds the DLL, which is then loaded by itself.".into() } else if self.changed() { "No mistakes. Ctrl+S saves it, and charts take the new version at once.".into() } else { "No mistakes.".into() };
                (format!("{state} {on}"), t.up)
            };
        let f = u.font();
        if text.lines().count() < 4 {
            u.c.wrapped(inner, &text, f, color);
            if let Some(f) = self.fault.as_ref().filter(|_| u.clicked(*low)) { self.code.go(f.at.0 - 1, f.at.1 - 1); let id = u.id("code"); u.m.focus = id; self.fresh = true; u.again(); }
            return;
        }
        let v: Vec<String> = text.lines().map(String::from).collect();
        let id = u.id("told");
        let hit = u.table(id, *low, &[col("", 2000, Align::Left)], v.len(), &mut None, &mut |i| { let l = &v[i]; Row { cells: vec![l.clone()], fg: Some(if l.contains("error") { t.down } else if l.contains("warning") { t.warn } else { t.dim }), ..Default::default() } });
        if let Some(l) = hit.click.map(|i| &v[i]) { if let Some(n) = place(l) { self.code.go(n - 1, 0); self.fresh = true; u.again(); } }
    }
}
fn place(l: &str) -> Option<usize> {
    let p = [".rs:", ".cpp(", ".cpp:", ".h(", ".hpp("].iter().find_map(|e| l.find(e).map(|k| k + e.len()))?;
    l[p..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok().filter(|n| *n > 0)
}
fn offer(u: &mut Ui, v: &[String], k: usize, caret: Rect, area: Rect) {
    let (h, w, t) = (u.px(22), u.px(210), u.t);
    let n = v.len() as i32;
    let y = if caret.b() + n * h + u.px(8) > area.b() { caret.y - n * h - u.px(6) } else { caret.b() + u.px(2) };
    let r = rect(caret.x.min(area.r() - w - u.px(14)), y, w, n * h + u.px(4));
    u.c.round(r, u.px(4), Some(t.raised), Some(t.accent2));
    let f = u.font();
    for (i, s) in v.iter().enumerate() {
        let q = rect(r.x + u.px(2), r.y + u.px(2) + i as i32 * h, r.w - u.px(4), h);
        if i == k.min(v.len() - 1) {
            u.c.fill(q, t.sel);
            let s = u.small();
            u.c.text_in(rect(q.x, q.y, q.w - u.px(8), q.h), "Tab", s, t.dim, Align::Right);
        }
        u.c.text_in(rect(q.x + u.px(8), q.y, q.w - u.px(16), q.h), s.trim_end_matches('('), f, t.text, Align::Left);
    }
}
impl App {
    pub fn edit_code(&mut self, p: Option<PathBuf>) {
        let old: Option<Hwnd> = self.dlgs.iter().find(|d| matches!(d.1 .0, Dlg::Code(_))).map(|d| *d.0);
        if let Some(w) = old {
            if let Some((Dlg::Code(c), _)) = self.dlgs.get_mut(&w) { c.want = p; }
            sys::redraw(w);
            return sys::front(w);
        }
        let c = CodeUi::new(self, p);
        self.open_dlg(Dlg::Code(Box::new(c)));
    }
}

impl App {
    pub fn build_code(&mut self) {
        self.edit_code(None);
        for (d, _) in self.dlgs.values_mut() { if let Dlg::Code(c) = d { c.go = true; } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_files_are_checked() {
        assert!(fits("My RSI 2") && fits("a-b_c (new)"));
        assert!(!fits("") && !fits("  ") && !fits("../x") && !fits("a/b") && !fits("a:b") && !fits(".hidden") && !fits("say \"x\""));
        assert!(compile(&first("My RSI 2"), "x").is_ok_and(|s| s.name == "My RSI 2"));
    }

    #[test]
    fn help_is_found_for_the_word_and_the_function_around_it() {
        let is = |l: &str, at| about(l, at).map(|w| w.0);
        assert_eq!(is("x = sma(close, 20)", 6), Some("sma(x, n)"));
        assert_eq!(is("x = sma(close, 20)", 9), Some("open, high, low, close"));
        assert_eq!(is("x = sma(max(a, b), 20)", 20), Some("sma(x, n)"));
        assert_eq!((is("x = 5", 5), is("", 0)), (None, None));
        assert!(found(help(), "moving average").iter().any(|w| w.1 == "ema(x, n)") && found(help(), "zzzz").is_empty());
        assert!(found(help(), "").len() > 100);
        let (r, c) = (found(sdk(false), ""), found(sdk(true), ""));
        assert!(r.len() > 60 && r.iter().any(|w| w.1.starts_with("vap(") && w.2.contains("Volume at price")) && r.iter().any(|w| w.1.starts_with("ema(")));
        assert!(c.len() > 30 && c.iter().any(|w| w.1.starts_with("double close(int i)")), "{c:?}");
    }

    #[test]
    fn words_are_offered_while_typing() {
        assert_eq!(offers("hi", "")[0], "high");
        assert!(offers("cross", "").contains(&"crossover(".to_string()));
        assert_eq!(offers("my_l", "my_level = 1 // my_long remark"), ["my_level"]);
        assert!(offers("h", "").is_empty() && offers("20", "200").is_empty());
    }

    #[test]
    fn the_line_of_a_compiler_message_is_found() {
        assert_eq!((place("  --> src\\lib.rs:12:5"), place("C:\\x\\a.cpp(7): error C2065: 'n'"), place("error: could not compile")), (Some(12), Some(7), None));
    }
}
