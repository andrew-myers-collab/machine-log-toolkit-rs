//! A small JSON reader and writer. The writer gives the same text as Python json.dump(indent=2).

use crate::num::py_repr;

/// A JSON value. Objects keep their key order. Integers and floats stay apart, as in Python.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    /// Value of a key in an object, or None.
    pub fn get(&self, key: &str) -> Option<&Json> {
        if let Json::Obj(items) = self {
            for item in items.iter() {
                if item.0 == key {
                    return Some(&item.1);
                }
            }
        }
        None
    }

    /// Short helper to build an object from (key, value) pairs.
    pub fn obj(pairs: Vec<(&str, Json)>) -> Json {
        let mut items: Vec<(String, Json)> = Vec::new();
        for (k, v) in pairs.into_iter() {
            items.push((k.to_string(), v));
        }
        Json::Obj(items)
    }

    pub fn str(text: &str) -> Json {
        Json::Str(text.to_string())
    }

    /// A float, or null when the value is None.
    pub fn opt_float(v: Option<f64>) -> Json {
        match v {
            Some(x) => Json::Float(x),
            None => Json::Null,
        }
    }
}

/// Parse one JSON document. Like Python, it accepts NaN, Infinity, and -Infinity.
pub fn parse(text: &str) -> Result<Json, String> {
    let mut p = Parser {
        s: text.chars().collect(),
        i: 0,
    };
    p.ws();
    let v = p.value()?;
    p.ws();
    if p.i != p.s.len() {
        return Err("extra data".to_string());
    }
    Ok(v)
}

struct Parser {
    s: Vec<char>,
    i: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn ws(&mut self) {
        while let Some(c) = self.peek() {
            if c == ' ' || c == '\t' || c == '\n' || c == '\r' {
                self.i += 1;
            } else {
                break;
            }
        }
    }

    fn lit(&mut self, word: &str) -> bool {
        let w: Vec<char> = word.chars().collect();
        if self.i + w.len() <= self.s.len() && self.s[self.i..self.i + w.len()] == w[..] {
            self.i += w.len();
            true
        } else {
            false
        }
    }

    fn digit_at(&self, i: usize) -> bool {
        match self.s.get(i) {
            Some(c) => c.is_ascii_digit(),
            None => false,
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        let c = match self.peek() {
            Some(c) => c,
            None => return Err("unexpected end of data".to_string()),
        };
        if c == '{' {
            return self.object();
        }
        if c == '[' {
            return self.array();
        }
        if c == '"' {
            let s = self.string()?;
            return Ok(Json::Str(s));
        }
        if self.lit("true") {
            return Ok(Json::Bool(true));
        }
        if self.lit("false") {
            return Ok(Json::Bool(false));
        }
        if self.lit("null") {
            return Ok(Json::Null);
        }
        if self.lit("NaN") {
            return Ok(Json::Float(f64::NAN));
        }
        if self.lit("Infinity") {
            return Ok(Json::Float(f64::INFINITY));
        }
        if self.lit("-Infinity") {
            return Ok(Json::Float(f64::NEG_INFINITY));
        }
        if c == '-' || c.is_ascii_digit() {
            return self.number();
        }
        Err(format!("unexpected character {:?}", c))
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.i;
        if self.peek() == Some('-') {
            self.i += 1;
        }
        if self.peek() == Some('0') {
            self.i += 1;
        } else if self.digit_at(self.i) {
            while self.digit_at(self.i) {
                self.i += 1;
            }
        } else {
            return Err("bad number".to_string());
        }
        let mut is_float = false;
        if self.peek() == Some('.') && self.digit_at(self.i + 1) {
            is_float = true;
            self.i += 1;
            while self.digit_at(self.i) {
                self.i += 1;
            }
        }
        if self.peek() == Some('e') || self.peek() == Some('E') {
            let save = self.i;
            self.i += 1;
            if self.peek() == Some('+') || self.peek() == Some('-') {
                self.i += 1;
            }
            if self.digit_at(self.i) {
                is_float = true;
                while self.digit_at(self.i) {
                    self.i += 1;
                }
            } else {
                self.i = save;
            }
        }
        let text: String = self.s[start..self.i].iter().collect();
        if !is_float {
            if let Ok(n) = text.parse::<i64>() {
                return Ok(Json::Int(n));
            }
        }
        match text.parse::<f64>() {
            Ok(x) => Ok(Json::Float(x)),
            Err(_) => Err("bad number".to_string()),
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        if self.i + 4 > self.s.len() {
            return Err("bad escape".to_string());
        }
        let text: String = self.s[self.i..self.i + 4].iter().collect();
        self.i += 4;
        if !text.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("bad escape".to_string());
        }
        u32::from_str_radix(&text, 16).map_err(|_| "bad escape".to_string())
    }

    fn string(&mut self) -> Result<String, String> {
        self.i += 1; // the opening quote
        let mut out = String::new();
        loop {
            let c = match self.peek() {
                Some(c) => c,
                None => return Err("unterminated string".to_string()),
            };
            self.i += 1;
            if c == '"' {
                return Ok(out);
            }
            if c == '\\' {
                let e = match self.peek() {
                    Some(e) => e,
                    None => return Err("unterminated string".to_string()),
                };
                self.i += 1;
                match e {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let hi = self.hex4()?;
                        let mut code = hi;
                        let is_high = (0xD800..0xDC00).contains(&hi);
                        if is_high && self.peek() == Some('\\') && self.s.get(self.i + 1) == Some(&'u') {
                            let save = self.i;
                            self.i += 2;
                            let lo = self.hex4()?;
                            if (0xDC00..0xE000).contains(&lo) {
                                code = 0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00);
                            } else {
                                self.i = save;
                            }
                        }
                        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                    }
                    _ => return Err("bad escape".to_string()),
                }
            } else if (c as u32) < 0x20 {
                return Err("control character in string".to_string());
            } else {
                out.push(c);
            }
        }
    }

    fn array(&mut self) -> Result<Json, String> {
        self.i += 1;
        let mut items: Vec<Json> = Vec::new();
        self.ws();
        if self.peek() == Some(']') {
            self.i += 1;
            return Ok(Json::Arr(items));
        }
        loop {
            self.ws();
            let v = self.value()?;
            items.push(v);
            self.ws();
            match self.peek() {
                Some(',') => self.i += 1,
                Some(']') => {
                    self.i += 1;
                    return Ok(Json::Arr(items));
                }
                _ => return Err("expected , or ]".to_string()),
            }
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.i += 1;
        let mut items: Vec<(String, Json)> = Vec::new();
        self.ws();
        if self.peek() == Some('}') {
            self.i += 1;
            return Ok(Json::Obj(items));
        }
        loop {
            self.ws();
            if self.peek() != Some('"') {
                return Err("expected a key".to_string());
            }
            let key = self.string()?;
            self.ws();
            if self.peek() != Some(':') {
                return Err("expected :".to_string());
            }
            self.i += 1;
            self.ws();
            let v = self.value()?;
            // A repeated key keeps its first place and takes the last value (Python dict).
            let mut found = false;
            for item in items.iter_mut() {
                if item.0 == key {
                    item.1 = v.clone();
                    found = true;
                }
            }
            if !found {
                items.push((key, v));
            }
            self.ws();
            match self.peek() {
                Some(',') => self.i += 1,
                Some('}') => {
                    self.i += 1;
                    return Ok(Json::Obj(items));
                }
                _ => return Err("expected , or }".to_string()),
            }
        }
    }
}

/// A JSON string with ASCII-only output, as Python json.dump writes it.
pub fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        let code = c as u32;
        if c == '"' {
            out.push_str("\\\"");
        } else if c == '\\' {
            out.push_str("\\\\");
        } else if c == '\n' {
            out.push_str("\\n");
        } else if c == '\r' {
            out.push_str("\\r");
        } else if c == '\t' {
            out.push_str("\\t");
        } else if code == 8 {
            out.push_str("\\b");
        } else if code == 12 {
            out.push_str("\\f");
        } else if code < 0x20 || code > 0x7e {
            let mut buf = [0u16; 2];
            let units = c.encode_utf16(&mut buf);
            for unit in units.iter() {
                out.push_str(&format!("\\u{:04x}", *unit));
            }
        } else {
            out.push(c);
        }
    }
    out.push('"');
    out
}

fn float_text(x: f64) -> String {
    if x.is_nan() {
        "NaN".to_string()
    } else if x.is_infinite() {
        if x > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    } else {
        py_repr(x)
    }
}

fn write_value(v: &Json, level: usize, out: &mut String) {
    match v {
        Json::Null => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Int(n) => out.push_str(&n.to_string()),
        Json::Float(x) => out.push_str(&float_text(*x)),
        Json::Str(s) => out.push_str(&quote(s)),
        Json::Arr(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&"  ".repeat(level + 1));
                write_value(item, level + 1, out);
            }
            out.push('\n');
            out.push_str(&"  ".repeat(level));
            out.push(']');
        }
        Json::Obj(items) => {
            if items.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&"  ".repeat(level + 1));
                out.push_str(&quote(&item.0));
                out.push_str(": ");
                write_value(&item.1, level + 1, out);
            }
            out.push('\n');
            out.push_str(&"  ".repeat(level));
            out.push('}');
        }
    }
}

/// Text of json.dump(v, indent=2) in Python (no final newline).
pub fn to_pretty(v: &Json) -> String {
    let mut out = String::new();
    write_value(v, 0, &mut out);
    out
}
