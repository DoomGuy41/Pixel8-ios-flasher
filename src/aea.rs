//! Apple's encrypted disk images (Apple Encrypted Archive, AEA1, profile 1), decrypted as they come.
//!
//! The key is wrapped in the archive's metadata with HPKE (RFC 9180: DHKEM P-256, HKDF-SHA256, AES-256-GCM) to a private key Apple
//! publishes at the address the metadata names. From it: a main key; a root header under AES-CTR and HMAC; then clusters, each a header
//! of sizes, checksums and MACs, chained by MAC, and its segments, each under its own key, compressed with LZFSE. Every segment is
//! authenticated and its SHA-256 checked.
use crate::{codec, num::*, pool, source::{self, Stream}, stop::{At, Progress, R, fail, other}, zip::Zip};
use aes::cipher::{KeyIvInit, StreamCipher};
use base64::{Engine, prelude::BASE64_STANDARD};
use p256::{SecretKey, elliptic_curve::sec1::ToEncodedPoint, pkcs8::DecodePrivateKey};
use ring::{aead, digest, hmac};
use std::{collections::HashMap, fs::OpenOptions, io::{Seek, SeekFrom, Write}, path::Path};

pub fn sha256(data: &[u8]) -> [u8; 32] {
    digest::digest(&digest::SHA256, data).as_ref().try_into().unwrap()
}
pub fn mac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut c = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, key));
    parts.iter().for_each(|p| c.update(p));
    c.sign().as_ref().try_into().unwrap()
}
fn expand(prk: &[u8], info: &[u8], size: usize) -> Vec<u8> {
    let (mut out, mut block) = (vec![], vec![]);
    for i in 1.. {
        block = mac(prk, &[&block, info, &[i]]).to_vec();
        out.extend(&block);
        if out.len() >= size {
            break;
        }
    }
    out.truncate(size);
    out
}
fn extract(salt: &[u8], key: &[u8]) -> [u8; 32] {
    mac(if salt.is_empty() { &[0; 32] } else { salt }, &[key])
}
fn hkdf(key: &[u8], salt: &[u8], info: &[u8], size: usize) -> Vec<u8> {
    expand(&extract(salt, key), info, size)
}

fn hpke_open(key: &SecretKey, enc: &[u8], sealed: &[u8]) -> R<Vec<u8>> {
    let ext = |suite: &[u8], salt: &[u8], label: &[u8], ikm: &[u8]| extract(salt, &[b"HPKE-v1", suite, label, ikm].concat());
    let exp = |suite: &[u8], prk: &[u8], label: &[u8], info: &[u8], n: usize| expand(prk, &[&(n as u16).to_be_bytes(), &b"HPKE-v1"[..], suite, label, info].concat(), n);
    let theirs = p256::PublicKey::from_sec1_bytes(enc).map_err(|e| other(format!("Apple's key: {e}")))?;
    let shared = p256::ecdh::diffie_hellman(key.to_nonzero_scalar(), theirs.as_affine());
    let mine = key.public_key().to_encoded_point(false);
    let kem = b"KEM\0\x10";
    let secret = exp(kem, &ext(kem, b"", b"eae_prk", shared.raw_secret_bytes()), b"shared_secret", &[enc, mine.as_bytes()].concat(), 32);
    let suite = b"HPKE\0\x10\0\x01\0\x02";
    let context = [&[0][..], &ext(suite, b"", b"psk_id_hash", b""), &ext(suite, b"", b"info_hash", b"")].concat();
    let secret = ext(suite, &secret, b"secret", b"");
    let (key, nonce) = (exp(suite, &secret, b"key", &context, 32), exp(suite, &secret, b"base_nonce", &context, 12));
    let key = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, &key).unwrap());
    let mut data = sealed.to_vec();
    let nonce = aead::Nonce::try_assume_unique_for_key(&nonce).unwrap();
    Ok(key.open_in_place(nonce, aead::Aad::empty(), &mut data).map_err(|_| other("Apple's key does not open this image"))?.to_vec())
}

fn ctr(data: &mut [u8], key: &[u8], iv: &[u8]) {
    ctr::Ctr128BE::<aes::Aes256>::new(key.into(), iv.into()).apply_keystream(data)
}

fn symmetric_key(meta: &HashMap<String, Vec<u8>>) -> R<Vec<u8>> {
    let get = |k: &str| meta.get(k).ok_or_else(|| other(format!("the image does not have {k}")));
    let url = String::from_utf8_lossy(get("com.apple.wkms.fcs-key-url")?).into_owned();
    if !url.starts_with("https://") {
        return fail("the key's address is not https"); // (nothing has authenticated it yet)
    }
    let pem = String::from_utf8_lossy(&source::fetch(&url)?).into_owned();
    let key = SecretKey::from_pkcs8_pem(&pem).or_else(|_| SecretKey::from_sec1_pem(&pem)).map_err(|e| other(format!("Apple's key: {e}")))?;
    let wrapped: serde_json::Value = serde_json::from_slice(get("com.apple.wkms.fcs-response")?).map_err(other)?;
    let part = |k: &str| BASE64_STANDARD.decode(wrapped[k].as_str().unwrap_or("")).map_err(other);
    hpke_open(&key, &part("enc-request")?, &part("wrapped-key")?)
}

struct Material {
    mac: Vec<u8>,
    key: Vec<u8>,
    iv: Vec<u8>,
}
fn material(m: Vec<u8>) -> Material {
    Material { mac: m[..32].to_vec(), key: m[32..64].to_vec(), iv: m[64..80].to_vec() }
}

fn take(f: &mut Stream, n: usize) -> R<Vec<u8>> {
    let mut b = vec![0; n];
    f.fill(&mut b)?;
    Ok(b)
}

/// The encrypted member `name` of the IPSW into `out`. What an earlier, stopped run left there is kept, whole clusters of it.
pub fn decrypt(ipsw: &Zip, name: &str, out: &Path, progress: Progress) -> R<()> {
    let e = ipsw.find(name)?;
    if e.method != 0 {
        return fail(format!("{name} is compressed in the IPSW"));
    }
    let mut f = ipsw.raw(e)?.stream(0, e.packed)?;
    let head = take(&mut f, 12)?;
    if head[..4] != *b"AEA1" || le32(&head, 4) & 0xffffff != 1 {
        return fail(format!("{name}: not an encrypted image of the known kind"));
    }
    let auth = take(&mut f, le32(&head, 8) as usize)?;
    let (mut meta, mut p) = (HashMap::new(), 0);
    while p < auth.len() {
        let n = if auth.len() - p < 4 { 0 } else { le32(&auth, p) as usize };
        if n < 4 || n > auth.len() - p {
            return fail(format!("{name}: bad metadata"));
        }
        let field = &auth[p + 4..p + n];
        let cut = field.iter().position(|&c| c == 0).unwrap_or(field.len());
        meta.insert(text(field), field.get(cut + 1..).unwrap_or(&[]).to_vec());
        p += n;
    }
    let salt = take(&mut f, 32)?;
    let main = hkdf(&symmetric_key(&meta)?, &salt, &[&b"AEA_AMK"[..], &head[4..8]].concat(), 32);
    let (root_mac, mut root, mut cluster_mac) = (take(&mut f, 32)?, take(&mut f, 48)?, take(&mut f, 32)?);
    let k = material(hkdf(&main, b"", b"AEA_RHEK", 80));
    if mac(&k.mac, &[&cluster_mac, &auth, &root, &(32 + auth.len() as u64).to_le_bytes()])[..] != root_mac[..] {
        return fail(format!("{name}: the key is not the right one"));
    }
    ctr(&mut root, &k.key, &k.iv);
    let (size, segment, per) = (le64(&root, 0), le32(&root, 16) as u64, le32(&root, 20) as usize);
    let (packing, sums) = (root[24], root[25]);
    if !b"-ez".contains(&packing) || ![0, 2].contains(&sums) {
        return fail(format!("{name}: compression {packing}, checksum {sums} are not known"));
    }
    let entry = if sums == 2 { 40 } else { 8 };

    let mut file = OpenOptions::new().create(true).read(true).write(true).truncate(false).open(out).at(out)?;
    let kept = file.metadata().at(out)?.len() / (per as u64 * segment);
    file.set_len(kept * per as u64 * segment).at(out)?;
    file.seek(SeekFrom::End(0)).at(out)?;
    let (mut written, mut cluster) = (0u64, 0u32);
    while written < size {
        let ckey = hkdf(&main, b"", &[&b"AEA_CK"[..], &cluster.to_le_bytes()].concat(), 32);
        let k = material(hkdf(&ckey, b"", b"AEA_CHEK", 80));
        let mut headers = take(&mut f, entry * per)?;
        let macs = take(&mut f, 32 + 32 * per)?;
        if mac(&k.mac, &[&macs, &headers, &(macs.len() as u64).to_le_bytes()])[..] != cluster_mac[..] {
            return fail(format!("{name}: part {cluster} is damaged"));
        }
        cluster_mac = macs[..32].to_vec();
        ctr(&mut headers, &k.key, &k.iv);
        let sizes: Vec<_> = (0..per).map(|i| (le32(&headers, i * entry) as usize, le32(&headers, i * entry + 4) as usize)).collect();
        if (cluster as u64) < kept {
            written += sizes.iter().map(|s| s.0 as u64).sum::<u64>();
            f.skip(sizes.iter().map(|s| s.1 as u64).sum());
            cluster += 1;
            continue;
        }
        let prk = extract(b"", &ckey);
        let open = |i: usize, mut data: Vec<u8>| -> R<Vec<u8>> {
            let k = material(expand(&prk, &[&b"AEA_SK"[..], &(i as u32).to_le_bytes()].concat(), 80));
            let bad = || other(format!("{name}: piece {i} of part {cluster} is damaged"));
            if mac(&k.mac, &[&data, &[0; 8]])[..] != macs[32 + 32 * i..64 + 32 * i] {
                return Err(bad());
            }
            ctr(&mut data, &k.key, &k.iv);
            if sizes[i].1 != sizes[i].0 {
                data = if packing == b'e' { codec::lzfse(&data, sizes[i].0)? } else { codec::inflate(&data)? };
            }
            if sums == 2 && sha256(&data)[..] != headers[i * entry + 8..i * entry + 40] {
                return Err(bad());
            }
            Ok(data)
        };
        // a few megabytes at a time: read here, in order; opened by all the processor's cores
        let live: Vec<usize> = (0..per).filter(|&i| sizes[i].0 > 0).collect();
        for group in live.chunks(4 * pool::workers()) {
            let mut data = Vec::with_capacity(group.len());
            for &i in group {
                data.push(std::sync::Mutex::new(Some(take(&mut f, sizes[i].1)?)));
            }
            pool::ordered(group.len(), group.len(), |j| open(group[j], data[j].lock().unwrap().take().unwrap()), |_, plain| {
                let plain = plain?;
                file.write_all(&plain).at(out)?;
                written += plain.len() as u64;
                Ok::<(), crate::stop::Stop>(())
            })?;
            progress(written, size)?;
        }
        cluster += 1;
    }
    if written != size {
        return fail(format!("{name}: {written} bytes, and it says {size}"));
    }
    file.sync_all().at(out)
}
