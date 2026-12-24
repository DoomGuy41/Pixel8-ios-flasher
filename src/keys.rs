//! What belongs to one phone: its SSH keys and the seed of its serial number and addresses. Made once, kept in the user's own folder.
use crate::{num::*, stop::{At, R, other}};
use base64::prelude::*;
use ring::{rand::{SecureRandom, SystemRandom}, signature::{Ed25519KeyPair, KeyPair}};
use std::{fs, io::Write, path::Path};

pub struct Keys {
    /// the line of authorized_keys
    pub authorized: Vec<u8>,
    /// the phone's own key, as dropbear keeps it
    pub host: Vec<u8>,
    pub seed: u64,
}

pub fn random<const N: usize>() -> R<[u8; N]> {
    let mut b = [0; N];
    SystemRandom::new().fill(&mut b).map_err(|_| other("this computer gives no random numbers"))?;
    Ok(b)
}

fn string(b: &[u8]) -> Vec<u8> {
    [&(b.len() as u32).to_be_bytes(), b].concat()
}
const KIND: &[u8] = b"ssh-ed25519";
const MAGIC: &[u8] = b"openssh-key-v1\0";
const BEGIN: &str = "-----BEGIN OPENSSH PRIVATE KEY-----";
const END: &str = "-----END OPENSSH PRIVATE KEY-----";

/// OpenSSH's file for a key without a password
fn write(secret: &[u8; 32], public: &[u8]) -> R<String> {
    let check: [u8; 4] = random()?;
    let mut private = [&check[..], &check, &string(KIND), &string(public), &string(&[secret, public].concat()), &string(b"")].concat();
    (1..).take(private.len().next_multiple_of(8) - private.len()).for_each(|i| private.push(i));
    let public = string(&[string(KIND), string(public)].concat());
    let all = BASE64_STANDARD.encode([MAGIC, &string(b"none"), &string(b"none"), &string(b""), &[0, 0, 0, 1], &public, &string(&private)].concat());
    let lines: Vec<&str> = (0..all.len()).step_by(70).map(|i| &all[i..all.len().min(i + 70)]).collect();
    Ok(format!("{BEGIN}\n{}\n{END}\n", lines.join("\n")))
}
fn read(file: &str) -> Option<[u8; 32]> {
    let inside = file.split_once(BEGIN)?.1.split_once(END)?.0;
    let all = BASE64_STANDARD.decode(inside.split_whitespace().collect::<String>()).ok()?;
    fn next<'a>(b: &mut &'a [u8]) -> Option<&'a [u8]> {
        let n = be32(b.get(..4)?, 0) as usize;
        let s = b.get(4..4 + n)?;
        *b = &b[4 + n..];
        Some(s)
    }
    let mut b = all.strip_prefix(MAGIC)?;
    if next(&mut b)? != b"none" || next(&mut b)? != b"none" {
        return None;
    }
    next(&mut b)?;
    b = b.get(4..)?;
    next(&mut b)?;
    let mut private = next(&mut b)?.get(8..)?;
    if next(&mut private)? != KIND {
        return None;
    }
    next(&mut private)?;
    next(&mut private)?.get(..32)?.try_into().ok()
}

fn create(path: &Path, data: &str) -> R<()> {
    let mut o = fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(path).at(path)?;
    f.write_all(data.as_bytes()).at(path)?;
    f.sync_all().at(path)
}

/// (secret, public)
fn key(path: &Path) -> R<([u8; 32], Vec<u8>)> {
    let there = path.exists();
    let secret = if there { read(&fs::read_to_string(path).at(path)?).ok_or_else(|| other(format!("{} is not a key", path.display())))? } else { random()? };
    let public = Ed25519KeyPair::from_seed_unchecked(&secret).map_err(other)?.public_key().as_ref().to_vec();
    if !there {
        create(path, &write(&secret, &public)?)?;
    }
    Ok((secret, public))
}

pub fn of_phone(folder: &Path) -> R<Keys> {
    fs::create_dir_all(folder).at(folder)?;
    #[cfg(unix)]
    fs::set_permissions(folder, std::os::unix::fs::PermissionsExt::from_mode(0o700)).at(folder)?;
    let (mine, host) = (key(&folder.join("id_phone"))?, key(&folder.join("ssh_host_ed25519_key"))?);
    let path = folder.join("phone.json");
    let seed = if path.exists() {
        let v: serde_json::Value = serde_json::from_slice(&fs::read(&path).at(&path)?).map_err(other)?;
        v["identity"].as_str().and_then(|s| u64::from_str_radix(s, 16).ok()).ok_or_else(|| other(format!("{} is damaged", path.display())))?
    } else {
        let seed = u64::from_le_bytes(random()?);
        create(&path, &format!("{{\"identity\": \"{seed:016x}\"}}"))?;
        seed
    };
    let public = BASE64_STANDARD.encode([string(KIND), string(&mine.1)].concat());
    Ok(Keys { authorized: format!("ssh-ed25519 {public} phone\n").into_bytes(), host: [string(KIND), string(&[&host.0[..], &host.1].concat())].concat(), seed })
}

#[test]
fn round() {
    let secret = random().unwrap();
    let public = Ed25519KeyPair::from_seed_unchecked(&secret).unwrap().public_key().as_ref().to_vec();
    assert_eq!(read(&write(&secret, &public).unwrap()), Some(secret));
}
