//! SSH key generation, import and export.

use russh::keys::ssh_key::LineEnding;
use russh::keys::ssh_key::private::{KeypairData, RsaKeypair};
use russh::keys::{Algorithm, EcdsaCurve, HashAlg, PrivateKey, decode_secret_key};
use serde::Serialize;

use crate::vault::StoredKey;

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct KeyView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub fingerprint: String,
    pub public: String,
    pub created: u64,
}

pub fn generate(kind: &str, comment: &str) -> Result<PrivateKey, String> {
    let mut rng = rand::rng();
    let ecdsa = |curve| Algorithm::Ecdsa { curve };
    let mut key = match kind {
        "ed25519" => PrivateKey::random(&mut rng, Algorithm::Ed25519),
        "ecdsa-256" => PrivateKey::random(&mut rng, ecdsa(EcdsaCurve::NistP256)),
        "ecdsa-384" => PrivateKey::random(&mut rng, ecdsa(EcdsaCurve::NistP384)),
        "ecdsa-521" => PrivateKey::random(&mut rng, ecdsa(EcdsaCurve::NistP521)),
        "rsa-2048" | "rsa-3072" | "rsa-4096" => {
            let bits = kind[4..].parse().unwrap();
            RsaKeypair::random(&mut rng, bits).and_then(|pair| PrivateKey::new(pair.into(), ""))
        }
        _ => return Err(format!("Unknown key type: {kind}")),
    }
    .map_err(|e| format!("Could not generate the key: {e}"))?;
    key.set_comment(clean(comment));
    Ok(key)
}

/// Some EC keys in PEM files are beyond our parser: old-style encryption, and
/// curves written out in full instead of by name (Apple's ssh-keygen does that).
const CONVERT: &str = "An old PEM file can be converted with: ssh-keygen -p -f <file>";

/// Reads a private key in OpenSSH, PEM (PKCS#1, PKCS#8, SEC1) or PuTTY format.
pub fn parse(text: &str, passphrase: Option<&str>) -> Result<PrivateKey, String> {
    let text = text.trim().replace("\r\n", "\n");
    let passphrase = passphrase.filter(|p| !p.is_empty());
    if text.starts_with("ssh-") || text.starts_with("ecdsa-") {
        return Err("This is a public key. The private one is needed: it starts with \"-----BEGIN\".".into());
    }
    let encrypted = text.contains("ENCRYPTED")
        || text.contains("Encryption: aes")
        || PrivateKey::from_openssh(&text).is_ok_and(|k| k.is_encrypted());
    if text.contains("BEGIN EC PRIVATE KEY") && text.contains("DEK-Info") {
        return Err(format!("This old format is not supported. {CONVERT}"));
    }
    match decode_secret_key(&text, passphrase) {
        Ok(key) if !key.is_encrypted() => Ok(key),
        _ if encrypted && passphrase.is_none() => {
            Err("The key is protected. Enter its passphrase.".into())
        }
        _ if encrypted => Err(format!("Could not decrypt the key. Check the passphrase. {CONVERT}")),
        _ => Err(format!("Could not read the key. Use OpenSSH, PEM or PuTTY (.ppk) format. {CONVERT}")),
    }
}

/// OpenSSH PEM, encrypted if a passphrase is given.
pub fn export(key: &PrivateKey, passphrase: &str) -> Result<String, String> {
    let fail = |e| format!("Could not export the key: {e}");
    let pem = if passphrase.is_empty() {
        key.to_openssh(LineEnding::LF)
    } else {
        key.encrypt(&mut rand::rng(), passphrase)
            .and_then(|k| k.to_openssh(LineEnding::LF))
    };
    pem.map(|p| p.to_string()).map_err(fail)
}

pub fn load(stored: &StoredKey) -> Result<PrivateKey, String> {
    parse(&stored.private, None).map_err(|e| format!("Key \"{}\": {e}", stored.name))
}

pub fn public_line(key: &PrivateKey) -> Result<String, String> {
    key.public_key().to_openssh().map_err(|e| e.to_string())
}

pub fn view(stored: &StoredKey) -> Result<KeyView, String> {
    let key = load(stored)?;
    Ok(KeyView {
        id: stored.id.clone(),
        name: stored.name.clone(),
        kind: describe(&key),
        fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        public: public_line(&key)?,
        created: stored.created,
    })
}

fn describe(key: &PrivateKey) -> String {
    match key.key_data() {
        KeypairData::Ed25519(_) => "Ed25519".into(),
        KeypairData::Rsa(pair) => format!("RSA {}", pair.key_size()),
        KeypairData::Ecdsa(_) => match key.algorithm() {
            Algorithm::Ecdsa { curve } => format!("ECDSA {}", curve.as_str().trim_start_matches("nistp")),
            other => other.to_string(),
        },
        _ => key.algorithm().to_string(),
    }
}

/// A comment ends up on one line of authorized_keys.
pub fn clean(comment: &str) -> String {
    comment.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn ssh_keygen(args: &[&str]) -> String {
        let out = Command::new("ssh-keygen").args(args).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap()
    }

    #[test]
    fn generated_keys_are_accepted_by_openssh() {
        let dir = tempfile::tempdir().unwrap();
        for kind in ["ed25519", "ecdsa-256", "ecdsa-384", "ecdsa-521", "rsa-2048", "rsa-3072"] {
            for pass in ["", "пароль 1"] {
                let key = generate(kind, "me@mac").unwrap();
                let path = dir.path().join(format!("{kind}{}", pass.len()));
                crate::vault::write_private(&path, export(&key, pass).unwrap().as_bytes()).unwrap();
                let public = ssh_keygen(&["-y", "-P", pass, "-f", path.to_str().unwrap()]);
                assert_eq!(public.trim(), public_line(&key).unwrap(), "{kind}");
            }
        }
    }

    #[test]
    fn imports_every_openssh_and_pem_format() {
        let dir = tempfile::tempdir().unwrap();
        for (i, (kind, format)) in [
            ("ed25519", "RFC4716"),
            ("rsa", "RFC4716"),
            ("rsa", "PEM"),
            ("rsa", "PKCS8"),
            ("ecdsa", "RFC4716"),
            ("ecdsa", "PEM"),
            ("ecdsa", "PKCS8"),
        ]
        .into_iter()
        .enumerate()
        {
            for pass in ["", "secret12"] {
                let path = dir.path().join(format!("k{i}{pass}"));
                let path = path.to_str().unwrap();
                ssh_keygen(&["-q", "-t", kind, "-m", format, "-N", pass, "-f", path]);
                let text = std::fs::read_to_string(path).unwrap();
                let label = format!("{kind} {format} pass={pass:?}");
                if kind == "ecdsa" && format != "RFC4716" && parse(&text, Some(pass)).is_err() {
                    // Not readable, but the advice we give must work.
                    assert!(parse(&text, Some(pass)).unwrap_err().contains("ssh-keygen -p"));
                    ssh_keygen(&["-q", "-p", "-P", pass, "-N", pass, "-f", path]);
                    let converted = std::fs::read_to_string(path).unwrap();
                    parse(&converted, Some(pass)).unwrap();
                    continue;
                }
                let key = parse(&text, Some(pass)).unwrap_or_else(|e| panic!("{label}: {e}"));
                let public = ssh_keygen(&["-y", "-P", pass, "-f", path]);
                let ours = public_line(&key).unwrap();
                let base = |s: &str| s.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
                assert_eq!(base(&public), base(&ours), "{label}");
                if !pass.is_empty() {
                    assert!(parse(&text, None).unwrap_err().contains("Enter its passphrase"), "{label}");
                    assert!(parse(&text, Some("wrong")).unwrap_err().contains("Check the passphrase"), "{label}");
                }
            }
        }
    }

    #[test]
    fn rejects_public_key_and_garbage() {
        assert!(parse("ssh-ed25519 AAAA me", None).unwrap_err().contains("public key"));
        assert!(parse("hello", None).is_err());
        assert_eq!(clean("a\nb "), "ab");
    }
}
