
fn split(line: &str) -> Vec<&str> {
    let mut fields: Vec<&str> = line.split(',').collect();
    if line.contains(',') {
        while fields.last() == Some(&"") {
            fields.pop();
        }
    }
    fields
}

fn java_double(text: &str) -> Option<f64> {
    let t = text.trim_matches(|c: char| c <= ' ');
    t.strip_suffix(['d', 'D', 'f', 'F']).unwrap_or(t).parse().ok()
}

fn java_color(text: &str) -> Option<[u8; 3]> {
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (radix, digits) = if let Some(d) = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")).or_else(|| rest.strip_prefix('#')) {
        (16, d)
    } else if rest.len() > 1 && rest.starts_with('0') {
        (8, &rest[1..])
    } else {
        (10, rest)
    };
    if digits.starts_with(['+', '-']) {
        return None;
    }
    let magnitude = i64::from_str_radix(digits, radix).ok()?;
    let v = i32::try_from(if negative { -magnitude } else { magnitude }).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}


#[derive(Debug, Clone, PartialEq)]
pub struct PriceLine {
    pub price: f64,
    pub color: [u8; 3],
    pub style: String,
}

#[derive(Debug, Default)]
pub struct PriceLineFile {
    pub lines: Vec<PriceLine>,
    pub notes: Vec<String>,
}

pub fn parse_price_lines(csv: &str, symbol: &str, ignore_symbol: bool, pips: f64) -> (PriceLineFile, bool) {
    let mut file = PriceLineFile::default();
    let mut rows = csv.lines();
    let Some(header) = rows.next().filter(|h| !h.is_empty()) else { return (file, true) };
    let (mut level, mut color, mut name, mut style, mut draw) = (None, None, None, None, None);
    for (i, column) in split(header).iter().enumerate() {
        let slot = match column.to_ascii_lowercase().as_str() {
            "price level" => &mut level,
            "symbol" => &mut name,
            "background color" => &mut color,
            "line style" => &mut style,
            "draw" => &mut draw,
            _ => continue,
        };
        *slot = Some(i);
    }
    let (Some(level), Some(color), Some(name)) = (level, color, name) else { return (file, true) };
    let ok = (|| {
        for row in rows {
            let f = split(row);
            if f.is_empty() || row.is_empty() {
                continue;
            }
            let price = java_double(f.get(1)?)?;
            let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
            let (front, back) = (java_color(f.get(3)?)?, java_color(f.get(4)?)?);
            let price = format!("{price:?}");
            let columns = [f[0], price.as_str(), f[2], &hex(front), &hex(back), "", "", "", "", "", "", "", "false"];
            file.notes.push(format!("\"{}\"\n", columns.join("\",\"")));
            if !(ignore_symbol || *f.get(name)? == symbol) {
                continue;
            }
            if let Some(draw) = draw {
                if f.get(draw)?.eq_ignore_ascii_case("no") {
                    continue;
                }
            }
            let price = (java_double(f.get(level)?)? / pips + 0.5).floor();
            let color = java_color(f.get(color)?)?;
            let style = match style {
                Some(i) => f.get(i)?.to_string(),
                None => "solid".to_string(),
            };
            file.lines.push(PriceLine { price, color, style });
        }
        Some(())
    })();
    (file, ok.is_some())
}


pub const NOTES_HEADER: &str = "\"Symbol\",\"Price Level\",\"Note\",\"Foreground Color\",\"Background Color\",\"Text Alignment\",\"Notification Enabled\",\"Sound Notification Enabled\",\"Notification Is Repeatable\",\"Delay Before Repeating\",\"Subscribing Offset\",\"Notification Sound\"\r\n";

const COLUMNS: [&str; 12] = [
    "SYMBOL",
    "PRICE LEVEL",
    "NOTE",
    "FOREGROUND COLOR",
    "BACKGROUND COLOR",
    "TEXT ALIGNMENT",
    "NOTIFICATION ENABLED",
    "SOUND NOTIFICATION ENABLED",
    "NOTIFICATION IS REPEATABLE",
    "DELAY BEFORE REPEATING",
    "SUBSCRIBNING OFFSET",
    "NOTIFICATION SOUND",
];

pub enum Source<'a> {
    Text(&'a str),
    Unreadable(&'a str),
}

pub fn merge_notes(sources: &[Source], last: f64, pips: f64) -> (String, bool) {
    let mut body = NOTES_HEADER.to_string();
    let mut push = |unit: &[String; 12]| body.push_str(&format!("\"{}\"\n", unit.join("\",\"")));
    for source in sources {
        match source {
            Source::Text(csv) => {
                let mut rows = csv.lines();
                let Some(header) = rows.next() else { continue };
                let header: Vec<String> = split(header).iter().map(|h| h.to_uppercase().replace('"', "")).collect();
                for row in rows {
                    let f = split(row);
                    let mut unit: [String; 12] = Default::default();
                    for (i, column) in header.iter().enumerate() {
                        let Some(value) = f.get(i) else { return (body, false) };
                        if let Some(slot) = COLUMNS.iter().position(|c| c == column) {
                            unit[slot] = value.replace('"', "");
                        }
                    }
                    push(&unit);
                }
            }
            Source::Unreadable(path) => {
                let mut price = last * pips - 5.0 * pips;
                while price < last * pips + 5.0 * pips {
                    let mut unit: [String; 12] = Default::default();
                    unit[1] = format!("{price:?}");
                    unit[2] = format!("ERROR: File {path} cannot be opened!");
                    unit[3] = "#ffffff".to_string();
                    unit[4] = "#9a2515".to_string();
                    push(&unit);
                    price += pips;
                }
            }
        }
    }
    (body, true)
}
