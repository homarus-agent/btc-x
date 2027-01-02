//! Template driven derivation for the `all-address-types` tool.
//!
//! Templates use a compact `m-44h-0h-0h-0-i` notation where `h` marks a
//! hardened element and `i` is the address index. A trailing `ih` marks an
//! address index that is itself hardened, for example `m-0h-0h-ih`.
//! This mirrors the notation used by the Python script of the same name.

use std::borrow::Cow;

use crate::address::{wif_compressed_on, AddressScheme};
use crate::error::{GenError, Result};
use crate::keys::ExtendedKey;
use crate::network::Network;
use crate::report::{TemplateAddress, TemplateGroup};

/// Every template the tool walks, in output order.
pub const TEMPLATES: [&str; 14] = [
    "m",
    "m-0-i",
    "m-0h-0-i",
    "m-0h-0h-0h",
    "m-44h-0h-0h-0",
    "m-44h-0h-0h-0-i",
    "m-44h-0h-0h-1-i",
    "m-49h-0h-0h-0-i",
    "m-49h-0h-0h-1-i",
    "m-84h-0h-0h-0-i",
    "m-84h-0h-0h-1-i",
    "m-86h-0h-0h-0-i",
    "m-86h-0h-0h-1-i",
    "m-86h-0h-0h-i",
];

/// A single parsed template element: the raw value plus its hardened flag.
type Element = (String, bool);

/// Turns `m-44h-0h-0h-0-i` into its individual path elements.
///
/// `i` and `ih` are kept verbatim as the address index placeholder, with `ih`
/// recording that the index is hardened; every other element is stored as a
/// decimal string with its hardened flag applied.
///
/// # Errors
/// Returns [`GenError::Usage`] when an element is neither a number, `i` nor
/// `ih`.
pub fn parse_template(template: &str) -> Result<Vec<Element>> {
    let mut elements = Vec::new();
    for token in template.split('-').skip(1) {
        let element = match token {
            "i" => ("i".to_string(), false),
            other if other.ends_with('h') && other[..other.len() - 1].parse::<u32>().is_ok() => {
                (other[..other.len() - 1].to_string(), true)
            }
            other if other.parse::<u32>().is_ok() => (other.to_string(), false),
            other => {
                return Err(GenError::Usage(format!(
                    "unsupported template element '{other}' in '{template}'"
                )));
            }
        };
        elements.push(element);
    }
    Ok(elements)
}

/// Picks the address scheme from the template's purpose (its first element).
pub fn scheme_for(template: &str) -> AddressScheme {
    match template.split('-').nth(1) {
        Some("49h") => AddressScheme::P2shP2wpkh,
        Some("84h") => AddressScheme::P2wpkh,
        Some("86h") => AddressScheme::P2tr,
        _ => AddressScheme::P2pkh,
    }
}

/// Renders a template as a human readable derivation path, for example
/// `m/44'/0'/0'/0/i`.
pub fn pattern_for(template: &str) -> String {
    template.replace('-', "/").replace('h', "'")
}

/// Builds the output group for a single mainnet template.
///
/// Templates that contain an address index produce `count` entries; the others
/// produce exactly one entry with a `null` index.
///
/// # Errors
/// Returns an error when a BIP32 derivation step fails.
pub fn build_group(master: &ExtendedKey, template: &str, count: usize) -> Result<TemplateGroup> {
    build_group_on(master, template, count, Network::Mainnet)
}

/// Builds the output group for a single template on `network`.
///
/// Templates containing a BIP44/49/84/86 purpose walk coin type `1'` on
/// non-mainnet networks. The `template` field keeps the configured template
/// name while the derivation paths show the actual network-specific path.
///
/// # Errors
/// Returns an error when a BIP32 derivation step fails.
pub fn build_group_on(
    master: &ExtendedKey,
    template: &str,
    count: usize,
    network: Network,
) -> Result<TemplateGroup> {
    let effective = template_for_network(template, network);
    let elements = parse_template(&effective)?;
    let scheme = scheme_for(template);
    let has_index = elements.iter().any(|(value, _)| value == "i");

    let mut addresses = Vec::new();
    for index in 0..count.max(1) {
        let index = if has_index { Some(index as u32) } else { None };
        let (node, path) = derive_node(master, &elements, index)?;
        let secret = node.secret_key()?;
        let public = node.public_key()?;

        addresses.push(TemplateAddress {
            index,
            derivation: path,
            script_type: scheme.common_name().to_string(),
            address: scheme.encode_on(&public, network)?.to_string(),
            public_key: hex::encode(public.inner.serialize()),
            private_key: hex::encode(secret.secret_bytes()),
            private_key_wif: wif_compressed_on(&secret, network)?,
        });
        if !has_index {
            break;
        }
    }

    Ok(TemplateGroup {
        template: template.to_string(),
        script_type: scheme.name().to_string(),
        derivation_pattern: pattern_for(&effective),
        addresses,
    })
}

/// Rewrites coin type `0h` to `1h` for BIP44/49/84/86 templates off mainnet.
fn template_for_network(template: &str, network: Network) -> Cow<'_, str> {
    if network.is_mainnet() {
        return Cow::Borrowed(template);
    }
    let mut parts: Vec<&str> = template.split('-').collect();
    if parts.len() >= 3 && matches!(parts[1], "44h" | "49h" | "84h" | "86h") && parts[2] == "0h" {
        parts[2] = "1h";
        Cow::Owned(parts.join("-"))
    } else {
        Cow::Borrowed(template)
    }
}

/// Walks `elements` from `master`, substituting `index` wherever `i` appears.
fn derive_node(
    master: &ExtendedKey,
    elements: &[Element],
    index: Option<u32>,
) -> Result<(ExtendedKey, String)> {
    let mut node = master.clone();
    let mut path = String::from("m");

    for (value, hardened) in elements {
        let child = if value == "i" {
            index.ok_or_else(|| {
                GenError::Usage("indexed template requires an address index".to_string())
            })?
        } else {
            value
                .parse::<u32>()
                .map_err(|_| GenError::Usage(format!("unsupported template element '{value}'")))?
        };

        node = node.derive_child(child, *hardened)?;
        path.push('/');
        path.push_str(&child.to_string());
        if *hardened {
            path.push('\'');
        }
    }

    Ok((node, path))
}

/// Builds every configured mainnet template group in [`TEMPLATES`] order.
///
/// # Errors
/// Returns an error when a BIP32 derivation step fails.
pub fn build_groups(master: &ExtendedKey, count: usize) -> Result<Vec<TemplateGroup>> {
    build_groups_on(master, count, Network::Mainnet)
}

/// Builds every configured template group for `network` in [`TEMPLATES`] order.
///
/// # Errors
/// Returns an error when a BIP32 derivation step fails.
pub fn build_groups_on(
    master: &ExtendedKey,
    count: usize,
    network: Network,
) -> Result<Vec<TemplateGroup>> {
    TEMPLATES
        .iter()
        .map(|template| build_group_on(master, template, count, network))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hardened_and_index_elements() {
        let elements = parse_template("m-44h-0h-0h-0-i").expect("parses");

        assert_eq!(
            elements,
            vec![
                ("44".to_string(), true),
                ("0".to_string(), true),
                ("0".to_string(), true),
                ("0".to_string(), false),
                ("i".to_string(), false),
            ]
        );
    }

    #[test]
    fn rejects_unknown_index_elements() {
        assert!(parse_template("m-44h-0h-0h-0-ihh").is_err());
        assert!(parse_template("m-44h-0h-0h-0-hi").is_err());
    }

    #[test]
    fn master_template_has_no_elements() {
        assert!(parse_template("m").expect("parses").is_empty());
    }

    #[test]
    fn renders_patterns_with_prime_marks() {
        assert_eq!(pattern_for("m-44h-0h-0h-0-i"), "m/44'/0'/0'/0/i");
        assert_eq!(pattern_for("m"), "m");
    }

    #[test]
    fn selects_scheme_from_purpose() {
        assert_eq!(scheme_for("m-49h-0h-0h-0-i"), AddressScheme::P2shP2wpkh);
        assert_eq!(scheme_for("m-84h-0h-0h-0-i"), AddressScheme::P2wpkh);
        assert_eq!(scheme_for("m-86h-0h-0h-i"), AddressScheme::P2tr);
        assert_eq!(scheme_for("m-0h-0-i"), AddressScheme::P2pkh);
        assert_eq!(scheme_for("m"), AddressScheme::P2pkh);
    }
}
