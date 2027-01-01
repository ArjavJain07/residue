//! Settings that decide where your traffic goes, and who may reach this PC.

use super::{why, Found, Outcome};
use crate::model::Item;
use crate::{reg, text};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub fn hosts_file() -> PathBuf {
    Path::new(&text::windows_dir()).join(r"System32\drivers\etc\hosts")
}
pub fn hosts(out: &mut Found) -> Outcome {
    match std::fs::read(hosts_file()) {
        Ok(bytes) => hosts_from(out, &String::from_utf8_lossy(&bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(why(e)),
    }
    Ok(())
}
pub fn hosts_from(out: &mut Found, text: &str) {
    for line in text.trim_start_matches('\u{feff}').lines() {
        let mut parts = line.split('#').next().unwrap_or("").split_whitespace();
        let Some(address) = parts.next() else { continue };
        for name in parts.map(str::to_lowercase) {
            out.add(Item::new("hosts", format!("{name} {address}"), name, &[("address", json!(address))]));
        }
    }
}

pub fn proxy(out: &mut Found) -> Outcome {
    let Some(key) = reg::open(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings").map_err(why)? else { return Ok(()) };
    if reg::number(&key, "ProxyEnable") == Some(1) {
        out.add(Item::new("proxy", "server", "Proxy server", &[("value", json!(reg::text(&key, "ProxyServer")))]));
    }
    let script = reg::text(&key, "AutoConfigURL");
    if !script.is_empty() {
        out.add(Item::new("proxy", "script", "Proxy setup script", &[("value", json!(script))]));
    }
    Ok(())
}

pub fn dns(out: &mut Found) -> Outcome {
    for family in ["Tcpip", "Tcpip6"] {
        let Some(root) = reg::open(&format!(r"HKLM\SYSTEM\CurrentControlSet\Services\{family}\Parameters\Interfaces")).map_err(why)? else {
            continue;
        };
        for (name, key) in out.keys(&root, "dns") {
            let servers = reg::text(&key, "NameServer");
            if !servers.is_empty() {
                out.add(Item::new(
                    "dns",
                    format!(r"{family}\{name}"),
                    format!("DNS server {servers}"),
                    &[("servers", json!(servers)), ("connection", json!(name))],
                ));
            }
        }
    }
    Ok(())
}

pub fn firewall(out: &mut Found) -> Outcome {
    let key = reg::open(r"HKLM\SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules")
        .map_err(why)?
        .ok_or("the list of firewall rules is missing")?;
    for (id, rule) in reg::values(&key) {
        if let Some(item) = firewall_rule(&id, &rule) {
            out.add(item);
        }
    }
    Ok(())
}
/// Only active rules that let something in from outside.
pub fn firewall_rule(id: &str, rule: &str) -> Option<Item> {
    let mut f: HashMap<String, &str> = HashMap::new();
    for part in rule.split('|') {
        if let Some((name, value)) = part.split_once('=') {
            f.entry(name.to_lowercase()).or_insert(value);
        }
    }
    let get = |name: &str| f.get(name).copied().unwrap_or("");
    if !get("action").eq_ignore_ascii_case("Allow") || !get("active").eq_ignore_ascii_case("TRUE") || !get("dir").eq_ignore_ascii_case("In")
    {
        return None;
    }
    let or = |value: &str, other: &str| if value.is_empty() { other.to_string() } else { value.to_string() };
    let name = get("name");
    let label = if name.is_empty() || name.starts_with('@') { id } else { name };
    Some(Item::new(
        "firewall",
        id,
        label,
        &[("command", json!(get("app"))), ("ports", json!(or(get("lport"), "any"))), ("from", json!(or(get("ra4"), "anywhere")))],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_active_inbound_rules_that_allow_count() {
        let rule = r"v2.30|Action=Allow|Active=TRUE|Dir=In|Protocol=6|LPort=80|LPort=443|App=C:\a.exe|Name=Web|";
        let r = firewall_rule("id", rule).unwrap();
        assert_eq!([r.name.clone(), r.text("ports"), r.text("from"), r.text("command")].join(" "), r"Web 80 anywhere C:\a.exe");
        for other in [rule.replace("Allow", "Block"), rule.replace("TRUE", "FALSE"), rule.replace("=In", "=Out")] {
            assert!(firewall_rule("id", &other).is_none());
        }
    }
    #[test]
    fn hosts_lines_are_read_without_comments() {
        let mut out = Found::default();
        hosts_from(&mut out, "# comment\r\n127.0.0.1 localhost\r\n  1.2.3.4\tBank.example www.bank.example # note\r\n\r\n");
        let ids: Vec<_> = out.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["localhost 127.0.0.1", "bank.example 1.2.3.4", "www.bank.example 1.2.3.4"]);
    }
}
