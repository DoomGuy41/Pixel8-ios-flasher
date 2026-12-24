//! Property lists: both kinds read, both written (the bytes are those Python's plistlib gives, which the port's images were made with).
use crate::{num::*, stop::{R, other}};
use base64::{Engine, prelude::BASE64_STANDARD};
use std::collections::{BTreeMap, HashMap};

pub type Dict = BTreeMap<String, Value>;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i128),
    Real(f64),
    Date(f64), // seconds since 2001
    Data(Vec<u8>),
    Text(String),
    List(Vec<Value>),
    Dict(Dict),
}

impl Value {
    pub fn dict(&self) -> Option<&Dict> {
        if let Value::Dict(d) = self { Some(d) } else { None }
    }
    pub fn dict_mut(&mut self) -> Option<&mut Dict> {
        if let Value::Dict(d) = self { Some(d) } else { None }
    }
    pub fn list(&self) -> &[Value] {
        if let Value::List(l) = self { l } else { &[] }
    }
    pub fn text(&self) -> Option<&str> {
        if let Value::Text(t) = self { Some(t) } else { None }
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.dict()?.get(key)
    }
    /// a text under a key
    pub fn say(&self, key: &str) -> Option<&str> {
        self.get(key)?.text()
    }
}
impl From<&str> for Value {
    fn from(s: &str) -> Value {
        Value::Text(s.into())
    }
}

pub fn read(data: &[u8]) -> R<Value> {
    let bad = || other("a property list that cannot be read");
    if data.starts_with(b"bplist00") {
        if data.len() < 40 {
            return Err(bad());
        }
        let t = data.len() - 32;
        let b = Binary { data, osize: data[t + 6] as usize, rsize: data[t + 7] as usize, table: be64(data, t + 24) as usize };
        return b.object(be64(data, t + 16) as usize, 0).ok_or_else(bad);
    }
    let s = std::str::from_utf8(data).map_err(|_| bad())?;
    let mut x = Xml { s, at: 0 };
    loop {
        let (tag, empty) = x.tag().ok_or_else(bad)?;
        if tag == "plist" {
            let (tag, empty) = x.tag().ok_or_else(bad)?;
            return x.value(tag, empty).ok_or_else(bad);
        }
        if !tag.starts_with(['?', '!']) {
            return x.value(tag, empty).ok_or_else(bad);
        }
    }
}

struct Binary<'a> {
    data: &'a [u8],
    osize: usize,
    rsize: usize,
    table: usize,
}
impl Binary<'_> {
    fn number(&self, at: usize, n: usize) -> Option<usize> {
        Some(self.data.get(at..at + n)?.iter().fold(0, |a, &b| a << 8 | b as usize))
    }
    fn object(&self, i: usize, depth: usize) -> Option<Value> {
        let at = self.number(self.table + i * self.osize, self.osize)?;
        let (kind, low) = (*self.data.get(at)? >> 4, (self.data[at] & 15) as usize);
        let at = at + 1;
        if depth > 200 {
            return None;
        }
        // (length, where the contents start)
        let sized = || if low < 15 { Some((low, at)) } else {
            let n = 1 << (self.data.get(at)? & 15);
            Some((self.number(at + 1, n)?, at + 1 + n))
        };
        let refs = |from: usize, n: usize| (0..n).map(|k| self.object(self.number(from + k * self.rsize, self.rsize)?, depth + 1)).collect::<Option<Vec<_>>>();
        Some(match kind {
            0 if low == 8 || low == 9 => Value::Bool(low == 9),
            1 => {
                let b = self.data.get(at..at + (1 << low))?;
                let v = b.iter().fold(0u128, |a, &b| a << 8 | b as u128) as i128;
                Value::Int(if low == 3 { v as i64 as i128 } else { v })
            }
            2 if low == 2 => Value::Real(f32::from_bits(self.number(at, 4)? as u32) as f64),
            2 if low == 3 => Value::Real(f64::from_bits(self.number(at, 8)? as u64)),
            3 => Value::Date((f64::from_bits(self.number(at, 8)? as u64) * 1e6).round_ties_even() / 1e6),
            4 => {
                let (n, at) = sized()?;
                Value::Data(self.data.get(at..at + n)?.to_vec())
            }
            5 => {
                let (n, at) = sized()?;
                Value::Text(String::from_utf8(self.data.get(at..at + n)?.to_vec()).ok()?)
            }
            6 => {
                let (n, at) = sized()?;
                let u: Vec<u16> = self.data.get(at..at + 2 * n)?.chunks(2).map(|c| be16(c, 0)).collect();
                Value::Text(String::from_utf16(&u).ok()?)
            }
            10 | 11 | 12 => {
                let (n, at) = sized()?;
                Value::List(refs(at, n)?)
            }
            13 => {
                let (n, at) = sized()?;
                let (keys, values) = (refs(at, n)?, refs(at + n * self.rsize, n)?);
                Value::Dict(keys.into_iter().zip(values).map(|(k, v)| if let Value::Text(k) = k { Some((k, v)) } else { None }).collect::<Option<_>>()?)
            }
            _ => return None,
        })
    }
}

struct Xml<'a> {
    s: &'a str,
    at: usize,
}
impl<'a> Xml<'a> {
    /// the next tag's name (its attributes dropped) and whether it is an <empty/> one; comments are passed over
    fn tag(&mut self) -> Option<(&'a str, bool)> {
        loop {
            let from = self.at + self.s[self.at..].find('<')? + 1;
            if self.s[from..].starts_with("!--") {
                self.at = from + self.s[from..].find("-->")? + 3;
                continue;
            }
            let to = from + self.s[from..].find('>')?;
            self.at = to + 1;
            let t = &self.s[from..to];
            return Some((t.trim_end_matches('/').split_whitespace().next()?, t.ends_with('/')));
        }
    }
    /// the text up to the closing tag
    fn inside(&mut self, tag: &str) -> Option<String> {
        let end = format!("</{tag}>");
        let to = self.at + self.s[self.at..].find(&end)?;
        let raw = &self.s[self.at..to];
        self.at = to + end.len();
        let (mut out, mut rest) = (String::new(), raw);
        while let Some(p) = rest.find('&') {
            out += &rest[..p];
            let e = p + rest[p..].find(';')?;
            match &rest[p + 1..e] {
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "amp" => out.push('&'),
                "quot" => out.push('"'),
                "apos" => out.push('\''),
                n => out.push(char::from_u32(if let Some(h) = n.strip_prefix("#x") { u32::from_str_radix(h, 16).ok()? } else { n.strip_prefix('#')?.parse().ok()? })?),
            }
            rest = &rest[e + 1..];
        }
        Some(out + rest)
    }
    fn value(&mut self, tag: &str, empty: bool) -> Option<Value> {
        let text = |x: &mut Self| if empty { Some(String::new()) } else { x.inside(tag) };
        Some(match tag {
            "true" | "false" => {
                if !empty {
                    self.inside(tag)?;
                }
                Value::Bool(tag == "true")
            }
            "string" => Value::Text(text(self)?),
            "integer" => {
                let t = text(self)?;
                Value::Int(match t.trim().strip_prefix("0x") {
                    Some(h) => i128::from_str_radix(h, 16).ok()?,
                    None => t.trim().parse().ok()?,
                })
            }
            "real" => Value::Real(text(self)?.trim().parse().ok()?),
            "data" => Value::Data(BASE64_STANDARD.decode(text(self)?.split_whitespace().collect::<String>()).ok()?),
            "date" => Value::Date(seconds(&text(self)?)?),
            "array" => {
                let mut out = vec![];
                while !empty {
                    let (t, e) = self.tag()?;
                    if t == "/array" {
                        break;
                    }
                    out.push(self.value(t, e)?);
                }
                Value::List(out)
            }
            "dict" => {
                let mut out = Dict::new();
                while !empty {
                    let (t, e) = self.tag()?;
                    if t == "/dict" {
                        break;
                    }
                    if t != "key" {
                        return None;
                    }
                    let key = if e { String::new() } else { self.inside("key")? };
                    let (t, e) = self.tag()?;
                    out.insert(key, self.value(t, e)?);
                }
                Value::Dict(out)
            }
            _ => return None,
        })
    }
}

/// 2026-12-24T18:00:00Z, in seconds since 2001
fn seconds(s: &str) -> Option<f64> {
    let n: Vec<i64> = s.trim().trim_end_matches('Z').split(['-', 'T', ':']).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d, h, min, sec] = n[..] else { return None };
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let days = 365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (153 * m + 2) / 5 + d - 1 - 730791;
    Some((days * 86400 + h * 3600 + min * 60 + sec) as f64)
}

// ---- the binary kind, written

#[derive(PartialEq, Eq, Hash)]
enum Key<'a> {
    Bool(bool),
    Int(i128),
    Real(u64),
    Date(u64),
    Data(&'a [u8]),
    Text(&'a str),
}
enum Object<'a> {
    Plain(&'a Value),
    Text(&'a str),
    List(Vec<usize>),
    Dict(Vec<usize>, Vec<usize>),
}
#[derive(Default)]
struct Flat<'a> {
    objects: Vec<Object<'a>>,
    seen: HashMap<Key<'a>, usize>,
}
impl<'a> Flat<'a> {
    fn plain(&mut self, key: Key<'a>, o: Object<'a>) -> usize {
        let n = self.objects.len();
        let i = *self.seen.entry(key).or_insert(n);
        if i == n {
            self.objects.push(o);
        }
        i
    }
    fn add(&mut self, v: &'a Value) -> usize {
        let key = match v {
            Value::Bool(b) => Key::Bool(*b),
            Value::Int(i) => Key::Int(*i),
            Value::Real(f) => Key::Real(f.to_bits()),
            Value::Date(f) => Key::Date(f.to_bits()),
            Value::Data(d) => Key::Data(d),
            Value::Text(t) => return self.plain(Key::Text(t), Object::Text(t)),
            Value::List(l) => {
                let me = self.objects.len();
                self.objects.push(Object::List(vec![]));
                self.objects[me] = Object::List(l.iter().map(|v| self.add(v)).collect());
                return me;
            }
            Value::Dict(d) => {
                let me = self.objects.len();
                self.objects.push(Object::List(vec![]));
                let keys = d.keys().map(|k| self.plain(Key::Text(k), Object::Text(k))).collect();
                self.objects[me] = Object::Dict(keys, d.values().map(|v| self.add(v)).collect());
                return me;
            }
        };
        self.plain(key, Object::Plain(v))
    }
}

pub fn binary(v: &Value) -> Vec<u8> {
    let mut flat = Flat::default();
    flat.add(v);
    let bytes = |n: usize| if n < 1 << 8 { 1 } else if n < 1 << 16 { 2 } else { 4 };
    let number = |out: &mut Vec<u8>, v: usize, n: usize| out.extend(&(v as u64).to_be_bytes()[8 - n..]);
    fn size(out: &mut Vec<u8>, token: u8, n: usize) {
        match n {
            0..15 => out.push(token | n as u8),
            15..0x100 => out.extend([token | 15, 0x10, n as u8]),
            0x100..0x10000 => {
                out.extend([token | 15, 0x11]);
                out.extend((n as u16).to_be_bytes())
            }
            _ => {
                out.extend([token | 15, 0x12]);
                out.extend((n as u32).to_be_bytes())
            }
        }
    }
    let (rsize, mut out, mut at) = (bytes(flat.objects.len()), b"bplist00".to_vec(), vec![]);
    for o in &flat.objects {
        at.push(out.len());
        match o {
            Object::Text(t) if t.is_ascii() => {
                size(&mut out, 0x50, t.len());
                out.extend(t.as_bytes());
            }
            Object::Text(t) => {
                let u: Vec<u16> = t.encode_utf16().collect();
                size(&mut out, 0x60, u.len());
                out.extend(u.iter().flat_map(|c| c.to_be_bytes()));
            }
            Object::Plain(Value::Bool(b)) => out.push(8 + *b as u8),
            Object::Plain(Value::Int(i)) => match *i {
                0..0x100 => out.extend([0x10, *i as u8]),
                0x100..0x10000 => {
                    out.push(0x11);
                    out.extend((*i as u16).to_be_bytes())
                }
                0x10000..0x100000000 => {
                    out.push(0x12);
                    out.extend((*i as u32).to_be_bytes())
                }
                0x8000000000000000.. => {
                    out.push(0x14);
                    out.extend(i.to_be_bytes())
                }
                _ => {
                    out.push(0x13);
                    out.extend((*i as i64).to_be_bytes())
                }
            },
            Object::Plain(Value::Real(f)) => {
                out.push(0x23);
                out.extend(f.to_be_bytes())
            }
            Object::Plain(Value::Date(f)) => {
                out.push(0x33);
                out.extend(f.to_be_bytes())
            }
            Object::Plain(Value::Data(d)) => {
                size(&mut out, 0x40, d.len());
                out.extend(d)
            }
            Object::Plain(_) => unreachable!(),
            Object::List(l) => {
                size(&mut out, 0xa0, l.len());
                l.iter().for_each(|&r| number(&mut out, r, rsize));
            }
            Object::Dict(k, v) => {
                size(&mut out, 0xd0, k.len());
                k.iter().chain(v).for_each(|&r| number(&mut out, r, rsize));
            }
        }
    }
    let (table, osize) = (out.len(), bytes(out.len()));
    at.iter().for_each(|&a| number(&mut out, a, osize));
    out.extend([0, 0, 0, 0, 0, 0, osize as u8, rsize as u8]);
    [at.len(), 0, table].iter().for_each(|&n| out.extend((n as u64).to_be_bytes()));
    out
}

/// The XML kind, for the lists with neither dates nor data that need it.
pub fn xml(v: &Value) -> R<Vec<u8>> {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
\"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n");
    fn escape(s: &str) -> String {
        s.replace("\r\n", "\n").replace('\r', "\n").replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    }
    fn write(out: &mut String, v: &Value, depth: usize) -> R<()> {
        let tabs = "\t".repeat(depth);
        match v {
            Value::Text(t) => *out += &format!("{tabs}<string>{}</string>\n", escape(t)),
            Value::Bool(b) => *out += &format!("{tabs}<{b}/>\n"),
            Value::Int(i) => *out += &format!("{tabs}<integer>{i}</integer>\n"),
            Value::Real(f) => *out += &format!("{tabs}<real>{f:?}</real>\n"),
            Value::List(l) if l.is_empty() => *out += &format!("{tabs}<array/>\n"),
            Value::Dict(d) if d.is_empty() => *out += &format!("{tabs}<dict/>\n"),
            Value::List(l) => {
                *out += &format!("{tabs}<array>\n");
                l.iter().try_for_each(|v| write(out, v, depth + 1))?;
                *out += &format!("{tabs}</array>\n");
            }
            Value::Dict(d) => {
                *out += &format!("{tabs}<dict>\n");
                for (k, v) in d {
                    *out += &format!("{tabs}\t<key>{}</key>\n", escape(k));
                    write(out, v, depth + 1)?;
                }
                *out += &format!("{tabs}</dict>\n");
            }
            Value::Data(_) | Value::Date(_) => return Err(other("a property list with data or dates is not written as XML here")),
        }
        Ok(())
    }
    write(&mut out, v, 0)?;
    Ok((out + "</plist>\n").into_bytes())
}
