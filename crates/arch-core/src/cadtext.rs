//! Zerlegt AutoCAD-Textcodes in einfache Zeilen.

use crate::scene::text_width;

#[derive(Clone, Debug)]
pub struct Run {
    pub text: String,
    pub h: f64,
    pub aci: Option<i32>,
    pub rgb: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct Row {
    pub runs: Vec<Run>,
    pub h: f64,
    /// 0 links, 1 Mitte, 2 rechts
    pub align: Option<u8>,
}

/// Ein %%-Code ab Position i: Ersatzzeichen und Anzahl verbrauchter Zeichen.
fn percent(s: &[char], i: usize) -> Option<(Option<char>, usize)> {
    if s.get(i) != Some(&'%') || s.get(i + 1) != Some(&'%') {
        return None;
    }
    Some(match s.get(i + 2)?.to_ascii_lowercase() {
        'd' => (Some('°'), 3),
        'c' => (Some('Ø'), 3),
        'p' => (Some('±'), 3),
        'u' | 'o' | 'k' => (None, 3),
        '%' => (Some('%'), 3),
        _ => {
            let digits: String = s.get(i + 2..i + 5)?.iter().collect();
            if !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let n: u32 = digits.parse().ok()?;
            if !(32..256).contains(&n) {
                return None;
            }
            (char::from_u32(n), 5)
        }
    })
}

/// \U+XXXX
fn unicode(s: &[char], i: usize) -> Option<char> {
    if s.get(i) != Some(&'\\') || !matches!(s.get(i + 1), Some('U' | 'u')) || s.get(i + 2) != Some(&'+') {
        return None;
    }
    let hex: String = s.get(i + 3..i + 7)?.iter().collect();
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    char::from_u32(u32::from_str_radix(&hex, 16).ok()?)
}

/// %%-Codes und \U+XXXX in einzeiligen Texten.
pub fn plain(s: &str) -> String {
    if !s.contains("%%") && !s.contains('\\') {
        return s.to_string();
    }
    let s: Vec<char> = s.chars().collect();
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if let Some((c, n)) = percent(&s, i) {
            o.extend(c);
            i += n;
        } else if let Some(c) = unicode(&s, i) {
            o.push(c);
            i += 7;
        } else {
            o.push(s[i]);
            i += 1;
        }
    }
    o
}

#[derive(Clone, Copy)]
struct State {
    h: f64,
    aci: Option<i32>,
    rgb: Option<u32>,
}

struct Builder {
    rows: Vec<Row>,
    buf: String,
    st: State,
    align: Option<u8>,
}

impl Builder {
    fn row(&mut self) -> &mut Row {
        self.rows.last_mut().unwrap()
    }
    fn end(&mut self) {
        if !self.buf.is_empty() {
            let run = Run { text: std::mem::take(&mut self.buf), h: self.st.h, aci: self.st.aci, rgb: self.st.rgb };
            self.row().runs.push(run);
        }
    }
    fn line_break(&mut self) {
        self.end();
        let h = self.st.h;
        if self.row().h <= 0.0 {
            self.row().h = h;
        }
        let align = self.align;
        self.rows.push(Row { align, ..Row::default() });
    }
}

/// Formatierter Absatztext (MTEXT) → Zeilen mit Teilstücken, umbrochen auf width (0 = kein Umbruch).
pub fn rows(s: &str, height: f64, width: f64, wf: f64) -> Vec<Row> {
    let s: Vec<char> = s.chars().collect();
    let mut b = Builder {
        rows: vec![Row::default()],
        buf: String::new(),
        st: State { h: height, aci: None, rgb: None },
        align: None,
    };
    let mut stack = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        i += 1;
        match c {
            '{' => {
                b.end();
                stack.push(b.st);
                continue;
            }
            '}' => {
                b.end();
                if let Some(st) = stack.pop() {
                    b.st = st;
                }
                continue;
            }
            '\r' => {
                if s.get(i) == Some(&'\n') {
                    i += 1;
                }
                b.line_break();
                continue;
            }
            '\n' => {
                b.line_break();
                continue;
            }
            '\t' => {
                b.buf.push_str("    ");
                continue;
            }
            '^' => match s.get(i) {
                Some('I') => {
                    b.buf.push_str("    ");
                    i += 1;
                    continue;
                }
                Some('J') => {
                    b.line_break();
                    i += 1;
                    continue;
                }
                Some('M') => {
                    i += 1;
                    continue;
                }
                _ => {}
            },
            '%' => {
                if let Some((ch, n)) = percent(&s, i - 1) {
                    b.buf.extend(ch);
                    i += n - 1;
                    continue;
                }
            }
            _ => {}
        }
        if c != '\\' || i >= s.len() {
            b.buf.push(c);
            continue;
        }
        if let Some(u) = unicode(&s, i - 1) {
            b.buf.push(u);
            i += 6;
            continue;
        }
        let k = s[i];
        match k {
            'P' | 'X' | 'n' | 'N' => {
                b.line_break(); // N = Spaltenwechsel: untereinander
                i += 1;
            }
            '~' => {
                b.buf.push('\u{A0}');
                i += 1;
            }
            '\\' | '{' | '}' => {
                b.buf.push(k);
                i += 1;
            }
            'L' | 'l' | 'O' | 'o' | 'K' | 'k' => i += 1,
            'A' | 'C' | 'c' | 'F' | 'f' | 'H' | 'h' | 'p' | 'Q' | 'T' | 'W' | 'S' => {
                let Some(e) = s[i..].iter().position(|c| *c == ';').map(|n| i + n) else {
                    i += 1;
                    continue;
                };
                let a: String = s[i + 1..e].iter().collect();
                i = e + 1;
                match k {
                    'H' | 'h' => {
                        b.end();
                        let num = a.trim_end_matches(['x', 'X']);
                        if let Ok(h) = num.trim().parse::<f64>()
                            && h > 0.0
                        {
                            b.st.h = if num.len() < a.len() { b.st.h * h } else { h };
                        }
                    }
                    'C' => {
                        b.end();
                        if let Ok(n) = a.trim().parse() {
                            b.st.aci = Some(n);
                            b.st.rgb = None;
                        }
                    }
                    'c' => {
                        b.end();
                        if let Ok(n) = a.trim().parse::<u32>() {
                            b.st.rgb = Some((n & 255) << 16 | n & 0xFF00 | n >> 16 & 255);
                        }
                    }
                    'p' => {
                        if let Some(q) = a.find('q').and_then(|q| a[q + 1..].chars().next()) {
                            b.align = match q {
                                'c' => Some(1),
                                'r' => Some(2),
                                'l' | 'j' | 'd' => Some(0),
                                _ => None,
                            };
                            let al = b.align;
                            b.row().align = al;
                        }
                    }
                    'S' => b.buf.push_str(a.replace("^ ", "").replace(['#', '^'], "/").trim()),
                    _ => {}
                }
            }
            _ => b.buf.push(c), // unbekannt: Backslash stehen lassen
        }
    }
    b.end();
    let mut rows = b.rows;
    for r in &mut rows {
        r.h = r.runs.iter().fold(r.h, |h, x| h.max(x.h));
        if r.h <= 0.0 {
            r.h = height;
        }
    }
    while rows.len() > 1 && rows.last().is_some_and(|r| r.runs.is_empty()) {
        rows.pop();
    }
    if width > 0.0 { wrap(rows, width, wf) } else { rows }
}

fn wrap(src: Vec<Row>, width: f64, wf: f64) -> Vec<Row> {
    let mut dst: Vec<Row> = Vec::with_capacity(src.len());
    for r in src {
        let mut x = 0.0;
        dst.push(Row { runs: Vec::new(), h: r.h, align: r.align });
        for run in &r.runs {
            let same = |t: &str| Run { text: t.to_string(), ..run.clone() };
            let mut b = String::new();
            for word in words(&run.text) {
                let w = text_width(word) * run.h * wf;
                let vis = text_width(word.trim_end_matches(' ')) * run.h * wf;
                if x > 0.0 && x + vis > width * 1.02 {
                    if !b.is_empty() {
                        dst.last_mut().unwrap().runs.push(same(b.trim_end_matches(' ')));
                        b.clear();
                    }
                    dst.push(Row { runs: Vec::new(), h: r.h, align: r.align });
                    x = 0.0;
                }
                b.push_str(word);
                x += w;
            }
            if !b.is_empty() {
                dst.last_mut().unwrap().runs.push(same(&b));
            }
        }
    }
    dst
}

/// Wörter samt nachfolgenden Leerzeichen.
fn words(s: &str) -> Vec<&str> {
    let mut o = Vec::new();
    let mut from = 0;
    let mut space = false;
    for (i, c) in s.char_indices() {
        if space && c != ' ' {
            o.push(&s[from..i]);
            from = i;
        }
        space = c == ' ';
    }
    if from < s.len() {
        o.push(&s[from..]);
    }
    o
}
