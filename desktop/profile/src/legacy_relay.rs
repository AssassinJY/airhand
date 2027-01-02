//! Both sides of a 0.5 installation used the same primary relay. Additional
//! [[relay]] entries were controller-only. Never use them to seed a host.
use crate::{DEFAULT_SERVER, DEFAULT_SERVER_FP, Relay, pin};
use airhand_link::net::{format_fingerprint, parse_fingerprint};
use anyhow::{Context, Result, ensure};
use toml_edit::{DocumentMut, Item};

// 0.5 removed each setting equal to its compile-time default. Its generated
// header recorded both old defaults. Comments can corroborate the new build's
// defaults but can never supply a new address or certificate by themselves.
fn recorded<'a>(header: &'a str, prefixes: &[&str]) -> Result<&'a str> {
    let mut matches = header
        .lines()
        .map(str::trim)
        .filter_map(|line| prefixes.iter().find_map(|prefix| line.strip_prefix(prefix)));
    let first = matches.next().context("missing legacy relay default; set server and server_fp explicitly in the old configuration")?;
    ensure!(matches.next().is_none(), "ambiguous legacy relay default");
    Ok(first.trim())
}

/// Return the primary address, explicit pin, and same-address first-use
/// certificate. A retained trust record for another address is never applied.
pub fn primary(doc: &DocumentMut) -> Result<(Relay, Option<[u8; 32]>)> {
    ensure!(
        !["relays", "lan", "fingerprint", "tofu"]
            .iter()
            .any(|k| doc.contains_key(k)),
        "mixed legacy and native relay settings"
    );
    let header = doc
        .iter()
        .next()
        .and_then(|(key, item)| {
            if let Some(table) = item.as_table() {
                table.decor().prefix()
            } else {
                doc.key(key)?.leaf_decor().prefix()
            }
        })
        .and_then(|s| s.as_str())
        .unwrap_or_default();
    let server = match doc.get("server") {
        Some(item) => item.as_str().context("invalid legacy server")?.trim(),
        None => {
            let old = recorded(
                header,
                &[
                    "# 中转服务器地址 host:port（UDP）。不设置时使用编译进程序的地址：",
                    "# Relay server address host:port (UDP). Without it the address built into the program is used: ",
                ],
            )?;
            ensure!(old == DEFAULT_SERVER.trim(), "legacy default relay changed");
            DEFAULT_SERVER.trim()
        }
    };
    let fingerprint = match doc.get("server_fp") {
        Some(item) => item.as_str().context("invalid legacy server_fp")?,
        None => {
            let old = recorded(
                header,
                &[
                    "# 设为 \"\" 表示不固定指纹：第一次连接时记住服务器的证书（下面的 [server_trust]），之后证书变了就拒绝连接。不设置时使用编译进程序的指纹：",
                    "# \"\" means no fixed fingerprint: the server's certificate is remembered on the first connection ([server_trust] below) and a different one is refused later. Without it the built-in fingerprint is used: ",
                ],
            )?;
            let old = match old {
                "（未设置，第一次连接时记住服务器的证书）"
                | "(none, the server's certificate is remembered on the first connection)" => "",
                value => value,
            };
            ensure!(
                pin(old)? == pin(DEFAULT_SERVER_FP)?,
                "legacy default pin changed"
            );
            DEFAULT_SERVER_FP
        }
    };
    let relay = Relay::new("", server, fingerprint)?;
    let Some(trust) = doc.get("server_trust") else {
        return Ok((relay, None));
    };
    let old_server = trust
        .get("server")
        .and_then(Item::as_str)
        .context("invalid legacy trust address")?
        .trim();
    let old_fp = trust
        .get("fp")
        .and_then(Item::as_str)
        .context("missing legacy trust fingerprint")?;
    let fp = parse_fingerprint(old_fp)?.context("invalid legacy trust fingerprint")?;
    if old_server != server {
        ensure!(
            crate::address(old_server)? != relay.server,
            "ambiguous legacy trust address"
        );
        return Ok((relay, None));
    }
    if !relay.fingerprint.is_empty() {
        ensure!(
            relay.fingerprint == format_fingerprint(&fp),
            "conflicting legacy relay certificates"
        );
        return Ok((relay, None));
    }
    Ok((relay, Some(fp)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn implicit_relay_must_match_old_build() {
        let fp = if DEFAULT_SERVER_FP.is_empty() {
            "(none, the server's certificate is remembered on the first connection)"
        } else {
            DEFAULT_SERVER_FP
        };
        let text = format!(
            "# Relay server address host:port (UDP). Without it the address built into the program is used: {DEFAULT_SERVER}\n# \"\" means no fixed fingerprint: the server's certificate is remembered on the first connection ([server_trust] below) and a different one is refused later. Without it the built-in fingerprint is used: {fp}\n"
        );
        for body in ["[code]\n", "autostart = false\n[code]\n"] {
            let doc = format!("{text}{body}").parse().unwrap();
            assert_eq!(
                primary(&doc).unwrap().0,
                Relay::new("", DEFAULT_SERVER, DEFAULT_SERVER_FP).unwrap()
            );
        }
        assert!(primary(&format!("{text}{text}[code]").parse().unwrap()).is_err());
        assert!(primary(&"[code]".parse().unwrap()).is_err());
    }

    #[test]
    fn trust_is_never_reassigned_or_reset() {
        let input = |address: &str, pin: &str| {
            format!(
                "server='a:4433'\nserver_fp='{pin}'\n[server_trust]\nserver='{address}'\nfp='{}'",
                "12".repeat(32)
            )
            .parse()
            .unwrap()
        };
        assert_eq!(primary(&input("a:4433", "")).unwrap().1, Some([0x12; 32]));
        assert_eq!(primary(&input("b:4433", "")).unwrap().1, None);
        assert!(primary(&input("A:4433", "")).is_err());
        assert!(primary(&input("a:4433", &"13".repeat(32))).is_err());
    }
}
