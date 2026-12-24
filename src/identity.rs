//! What makes iOS take the phone for the iPhone its files are for: some properties of that iPhone's device tree, from the IPSW, handed to
//! the kernel at boot (HakiOS' arch/arm64/boot/mkidentity.py).
use crate::{codec, num::*, stop::{R, fail, other}};

struct Node<'a> {
    props: Vec<(String, &'a [u8])>,
    children: Vec<Node<'a>>,
}
impl<'a> Node<'a> {
    fn read(d: &'a [u8], at: &mut usize, depth: u32) -> Option<Node<'a>> {
        let head = d.get(*at..*at + 8).filter(|_| depth < 64)?;
        *at += 8;
        let mut n = Node { props: vec![], children: vec![] };
        for _ in 0..le32(head, 0) {
            let size = (le32(d.get(*at..*at + 36)?, 32) & 0x7fffffff) as usize;
            n.props.push((text(&d[*at..*at + 32]), d.get(*at + 36..*at + 36 + size)?));
            *at += 36 + size.next_multiple_of(4);
        }
        for _ in 0..le32(head, 4) {
            n.children.push(Node::read(d, at, depth + 1)?);
        }
        Some(n)
    }
    fn get(&self, name: &str) -> R<&'a [u8]> {
        self.props.iter().find(|p| p.0 == name).map(|p| p.1).ok_or_else(|| other(format!("no {name} in the iPhone's device tree")))
    }
    fn child(&self, name: &str) -> R<&Node<'a>> {
        self.children.iter().find(|c| c.get("name").is_ok_and(|n| text(n) == name)).ok_or_else(|| other(format!("no {name} in the iPhone's device tree")))
    }
    /// without what is named in `skip`, or what iBoot fills in on an iPhone
    fn kept(&self, skip: &[&str]) -> Vec<(&str, &'a [u8])> {
        self.props.iter().filter(|(n, v)| !skip.contains(&&n[..]) && ![&b"syscfg/"[..], b"macaddr/", b"zeroes/"].iter().any(|p| v.starts_with(p))).map(|(n, v)| (&n[..], *v)).collect()
    }
}

/// one DER element: (tag, its value, what follows)
fn der(d: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (tag, mut n, mut at) = (*d.first()?, *d.get(1)? as usize, 2);
    if n & 0x80 != 0 {
        at += n & 0x7f;
        n = d.get(2..at)?.iter().fold(0, |a, &b| a << 8 | b as usize);
    }
    Some((tag, d.get(at..at.checked_add(n)?)?, &d[at + n..]))
}
/// the device tree in an IM4P: a sequence of "IM4P", type, description, payload
fn unwrap(d: &[u8]) -> Option<Vec<u8>> {
    let mut rest = der(d)?.1;
    let mut payload = (0, &d[..0]);
    for i in 0..4 {
        let (tag, value, after) = der(rest)?;
        if i == 0 && value != b"IM4P" {
            return None;
        }
        (payload, rest) = ((tag, value), after);
    }
    if payload.0 != 4 {
        return None;
    }
    Some(if payload.1.starts_with(b"bvx2") { codec::lzfse_some(payload.1, 16 << 20) } else { payload.1.to_vec() })
}

pub fn make(im4p: &[u8]) -> R<Vec<u8>> {
    let raw = unwrap(im4p).ok_or_else(|| other("the iPhone's device tree cannot be read"))?;
    let root = Node::read(&raw, &mut 0, 0).ok_or_else(|| other("the iPhone's device tree cannot be read"))?;
    let product = root.child("product")?;
    let soc = root.child("arm-io")?.get("compatible")?.split(|&c| c == 0).find_map(|v| v.strip_prefix(b"arm-io,")).ok_or_else(|| other("no processor in the iPhone's device tree"))?;
    let number = |name| product.get(name).and_then(|v| if v.len() >= 4 { Ok(le32(v, 0)) } else { fail("the iPhone's device tree cannot be read") });
    let height = number("artwork-device-subtype")?; // (the screen's, in pixels; the width goes with it)
    let width = match height { 1334 => 750, 1792 => 828, 2208 | 2688 => 1242, 2340 => 1080, 2436 => 1125, 2532 => 1170, 2556 => 1179, 2622 => 1206, 2778 => 1284, 2796 => 1290, 2868 => 1320, _ => return fail(format!("a screen {height} pixels high is not known")) };
    let root_skip = ["name", "#address-cells", "#size-cells", "AAPL,phandle", "clock-frequency", "platform-name", "time-stamp", "secure-root-prefix"];
    let skip = ["name", "AAPL,phandle"];
    let mut sections = [root.kept(&root_skip), product.kept(&skip), product.child("haptics")?.kept(&skip), product.child("camera")?.kept(&skip)];
    sections.iter_mut().filter(|s| s.is_empty()).for_each(|s| s.push(("hakios-placeholder", b"")));
    let name = |s: &[u8]| -> R<Vec<u8>> {
        let mut v = s.to_vec();
        v.resize(32, 0);
        if s.len() < 32 { Ok(v) } else { fail("a name in the iPhone's device tree is too long") }
    };
    let mut body = name(soc)?;
    body.extend(words(&[width, height, number("artwork-scale-factor")?]));
    body.extend(words(&sections.each_ref().map(|s| s.len() as u32)));
    for (n, v) in sections.iter().flatten() {
        body.extend(name(n.as_bytes())?);
        body.extend((v.len() as u32).to_le_bytes());
        body.extend(*v);
        pad(&mut body, 4);
    }
    Ok([&b"IDNT"[..], &words(&[1, 12 + body.len() as u32]), &body].concat())
}
