//! Wallet file generation, the Rust port of `gen_wallets.py`.
//!
//! Reads BIP39 mnemonics (one per line) from a seed file and, for each one,
//! derives the account-level wallet for the standard BIP44 / BIP49 / BIP84
//! paths.
//!
//! Every seed produces one Electrum wallet file per purpose plus the
//! public-only BTCPay Server import data (`btcpay-import.json` /
//! `btcpay-import.txt`).

use std::collections::{BTreeMap, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use bitcoin::bip32::Xpriv;
use bitcoin::{Address, PrivateKey};
use serde::Serialize;

use crate::cli::CliError;
use crate::error::{GenError, Result};
use crate::json;
use crate::keys::{render_path, ExtendedKey, KeyVersion, PathElement};
use crate::mnemonic;
use crate::network::Network;

/// The default seed file, matching the Python original.
const DEFAULT_INPUT: &str = "test-seeds.txt";

/// The default output directory, matching the Python original.
const DEFAULT_OUTDIR: &str = "wallets";

/// Electrum's `seed_version` for standard wallets.
const SEED_VERSION: u32 = 52;

/// One row of the Python `SCHEMES` table.
struct Scheme {
    /// The BIP purpose, for example `44`.
    purpose: u32,
    /// Human readable script type used in the BTCPay output.
    label: &'static str,
    /// Suffix appended to the derivation scheme string for BTCPay.
    btcpay_suffix: &'static str,
    /// SLIP-132 version used on mainnet.
    mainnet_version: KeyVersion,
    /// SLIP-132 version used on testnet.
    testnet_version: KeyVersion,
}

/// The three supported schemes, in the purpose order used by the Python
/// original.
const SCHEMES: [Scheme; 3] = [
    Scheme {
        purpose: 44,
        label: "legacy (P2PKH)",
        btcpay_suffix: "-[legacy]",
        mainnet_version: KeyVersion::Xpub,
        testnet_version: KeyVersion::Tpub,
    },
    Scheme {
        purpose: 49,
        label: "nested segwit (P2SH-P2WPKH)",
        btcpay_suffix: "",
        mainnet_version: KeyVersion::Ypub,
        testnet_version: KeyVersion::Upub,
    },
    Scheme {
        purpose: 84,
        label: "native segwit (P2WPKH)",
        btcpay_suffix: "",
        mainnet_version: KeyVersion::Zpub,
        testnet_version: KeyVersion::Vpub,
    },
];

/// Command line options accepted by the wallet generation tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalletOptions {
    /// Seed file to read mnemonics from.
    pub input: PathBuf,
    /// Inline key (mnemonic, master key or WIF) that replaces `input`.
    pub key: Option<String>,
    /// Directory the wallet files are written to.
    pub outdir: PathBuf,
    /// Optional BIP39 passphrase applied to all seeds.
    pub passphrase: String,
    /// Account index below the purpose / coin type level.
    pub account: u32,
    /// Use testnet coin type and key versions.
    pub testnet: bool,
    /// Bitcoin network used for coin type, key versions and reports.
    pub network: Network,
    /// Omit private keys from the Electrum files.
    pub watch_only: bool,
    /// Print per-item progress to stderr; warnings are always printed.
    pub verbose: bool,
}

impl Default for WalletOptions {
    fn default() -> Self {
        Self {
            input: PathBuf::from(DEFAULT_INPUT),
            key: None,
            outdir: PathBuf::from(DEFAULT_OUTDIR),
            passphrase: String::new(),
            account: 0,
            testnet: false,
            network: Network::Mainnet,
            watch_only: false,
            verbose: false,
        }
    }
}

/// Parses the arguments of the wallet generation tool, mirroring the Python
/// `argparse` setup (`--input`, `--outdir`, `--passphrase`, `--account`,
/// `--testnet`, `--watch-only`).
///
/// # Errors
/// Returns [`CliError::Help`] for `-h`/`--help`, [`CliError::Version`] for
/// `-V`/`--version`, and [`CliError::Invalid`] for unknown flags, missing
/// values or an out-of-range `--account`.
pub fn parse_args(program: &str, args: &[String]) -> std::result::Result<WalletOptions, CliError> {
    let mut options = WalletOptions::default();
    let mut input_set = false;
    let mut positional_only = false;
    let mut index = 0;

    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--" {
            positional_only = true;
            index += 1;
            continue;
        }
        if positional_only {
            return Err(CliError::Invalid(format!("unrecognized arguments: {arg}")));
        }

        match arg {
            "-h" | "--help" => return Err(CliError::Help(usage(program))),
            "-V" | "--version" => return Err(CliError::Version),
            "-v" | "--verbose" => options.verbose = true,
            "--testnet" => {
                options.testnet = true;
                options.network = Network::Testnet;
            }
            "--no-testnet" => {
                options.testnet = false;
                options.network = Network::Mainnet;
            }
            "--watch-only" => options.watch_only = true,
            "--no-watch-only" => options.watch_only = false,
            "--input" | "--outdir" | "--output" | "-o" | "--passphrase" | "--account" | "--key"
            | "--network" => {
                index += 1;
                let value = args.get(index).ok_or_else(|| {
                    CliError::Invalid(format!("argument {arg}: expected one argument"))
                })?;
                // `-o` and `--output` are aliases for the output directory.
                let flag = match arg {
                    "-o" | "--output" => "--outdir",
                    other => other,
                };
                if flag == "--input" {
                    input_set = true;
                }
                apply_value(&mut options, flag, value)?;
            }
            other => match inline_value(other) {
                Some((flag, value)) => {
                    let flag = if flag == "--output" { "--outdir" } else { flag };
                    if flag == "--input" {
                        input_set = true;
                    }
                    apply_value(&mut options, flag, value)?;
                }
                None => {
                    return Err(CliError::Invalid(format!(
                        "unrecognized arguments: {other}"
                    )));
                }
            },
        }
        index += 1;
    }

    if options.key.is_some() && input_set {
        return Err(CliError::Invalid(
            "argument --key: not allowed with argument --input".to_string(),
        ));
    }

    Ok(options)
}

/// Extracts the value of `--flag=value` style arguments.
fn inline_value(arg: &str) -> Option<(&str, &str)> {
    const VALUE_FLAGS: [&str; 7] = [
        "--input",
        "--outdir",
        "--output",
        "--passphrase",
        "--account",
        "--key",
        "--network",
    ];

    for flag in VALUE_FLAGS {
        if let Some(rest) = arg.strip_prefix(flag) {
            if let Some(value) = rest.strip_prefix('=') {
                return Some((flag, value));
            }
        }
    }
    None
}

/// Stores `value` for `flag` on `options`.
fn apply_value(
    options: &mut WalletOptions,
    flag: &str,
    value: &str,
) -> std::result::Result<(), CliError> {
    match flag {
        "--input" => options.input = PathBuf::from(value),
        "--key" => options.key = Some(value.to_string()),
        "--outdir" => options.outdir = PathBuf::from(value),
        "--passphrase" => options.passphrase = value.to_string(),
        "--account" => {
            let account = value.parse::<u32>().map_err(|_| {
                CliError::Invalid(format!("argument --account: invalid int value: '{value}'"))
            })?;
            // BIP32 hardened indices add 2^31 to the account number, so larger
            // values would overflow during derivation.
            if account > 2_147_483_647 {
                return Err(CliError::Invalid(
                    "argument --account: must be at most 2147483647".to_string(),
                ));
            }
            options.account = account;
        }
        "--network" => {
            let network = Network::from_name(value).ok_or_else(|| {
                CliError::Invalid(format!(
                    "argument --network: invalid choice: '{value}' (choose from {})",
                    Network::CHOICES
                ))
            })?;
            options.network = network;
            options.testnet = network == Network::Testnet;
        }
        _ => unreachable!("only value flags are dispatched here"),
    }
    Ok(())
}

/// The `--help` text, mirroring the Python argparse output.
fn usage(program: &str) -> String {
    let indent = " ".repeat(8 + program.len());
    format!(
        "usage: {program} [-h] [-V] [-v] [--input INPUT] [--key KEY] [--outdir OUTDIR]\n\
         {indent}[-o OUTPUT] [--passphrase PASSPHRASE] [--account ACCOUNT]\n\
         {indent}[--network NETWORK] [--testnet | --no-testnet]\n\
         {indent}[--watch-only | --no-watch-only]\n\n\
         Generate Electrum / BTCPay importable wallets from BIP39 seeds.\n\
         Warnings go to stderr; per-item progress needs -v. stdout is empty.\n\n\
         options:\n  \
         -h, --help            (flag) show this help message and exit\n  \
         -V, --version         (flag) print '{program} <version>' and exit\n  \
         -v, --verbose         (flag) print per-item progress to stderr\n  \
         --input INPUT         (STRING, optional) seed file (default: {DEFAULT_INPUT})\n  \
         --key KEY             (STRING, optional) inline key: BIP39 mnemonic,\n                        \
         BIP32 master key (xprv...) or WIF private key; overrides --input\n  \
         --outdir OUTDIR, -o OUTPUT, --output OUTPUT\n                        \
         (STRING, optional) output directory (default: {DEFAULT_OUTDIR});\n                        \
         both --output DIR and --output=DIR accepted\n  \
         --passphrase PASSPHRASE\n                        \
         (STRING, optional) BIP39 passphrase applied to all seeds\n  \
         --account ACCOUNT     (INTEGER, optional) account index, 0..2147483647\n                        \
         (default: 0)\n  \
         --network NETWORK     (STRING, optional) one of mainnet, testnet, signet\n                        \
         or regtest (default: mainnet). Both --network NETWORK and\n                        \
         --network=NETWORK accepted.\n  \
         --testnet, --no-testnet\n                        \
         (flag pair, optional) shorthand for --network testnet / mainnet\n  \
         --watch-only, --no-watch-only\n                        \
         (flag pair, optional) omit private keys from Electrum files\n\n\
         exit codes:\n\
           0  success\n\
           1  runtime failure (I/O or derivation error)\n\
           2  usage error (bad arguments, invalid options or an out-of-range value)\n"
    )
}

/// One seed line's derivation result.
struct SeedWallets {
    /// The master fingerprint, hex encoded.
    fingerprint: String,
    /// One derived account per scheme, in purpose order.
    accounts: Vec<DerivedAccount>,
}

/// The account-level extended keys for one scheme.
struct DerivedAccount {
    /// The scheme this account was derived for.
    scheme: &'static Scheme,
    /// The account extended private key (SLIP-132 prefixed).
    xprv: String,
    /// The account extended public key (SLIP-132 prefixed).
    xpub: String,
    /// The derivation path, for example `m/84'/0'/0'`.
    path: String,
}

/// What one run produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunReport {
    /// Number of seeds or keys processed.
    pub items: usize,
    /// What was processed: `"seed"` or `"key"`.
    pub item: &'static str,
}

/// Generates the wallet files described by `options`, printing the same
/// progress lines as the Python original.
///
/// Returns the number of seeds or keys that were processed.
///
/// # Errors
/// Returns [`GenError::Usage`] when the input file is missing, the inline key
/// is not recognized, or no valid seed was found, and [`GenError::Io`] /
/// [`GenError::Derivation`] for file and key derivation problems.
pub fn run(options: &WalletOptions) -> Result<RunReport> {
    match &options.key {
        Some(key) => run_inline_key(key, options),
        None => run_seed_file(options),
    }
}

/// The file based flow: derive wallets for every mnemonic line.
fn run_seed_file(options: &WalletOptions) -> Result<RunReport> {
    let content = read_seed_file(&options.input)?;
    std::fs::create_dir_all(&options.outdir)?;

    let mut seen = HashSet::new();
    let mut entries: Vec<BtcpayEntry> = Vec::new();
    let mut seed_counter = 0usize;

    for (line_number, phrase) in read_mnemonics(&content) {
        if !seen.insert(phrase.clone()) {
            eprintln!("[line {line_number}] duplicate seed, skipping");
            continue;
        }

        let parsed = match mnemonic::parse(&phrase) {
            Ok(parsed) => parsed,
            Err(_) => {
                eprintln!(
                    "[line {line_number}] invalid BIP39 mnemonic (bad word or checksum), \
                     skipping"
                );
                continue;
            }
        };

        seed_counter += 1;
        let seed = parsed.to_seed(&options.passphrase);
        let network = effective_network(options);
        let master = ExtendedKey::master_on(&seed, network)?;
        derive_and_write_wallets(
            &format!("[line {line_number}]"),
            seed_counter,
            "seed",
            line_number,
            &master,
            options,
            &mut entries,
        )?;
    }

    if entries.is_empty() {
        return Err(GenError::Usage(
            "No valid seeds found, nothing written.".to_string(),
        ));
    }

    write_btcpay_files(&options.outdir, &entries)?;

    Ok(RunReport {
        items: seed_counter,
        item: "seed",
    })
}

/// The inline flow: derive wallets for a single mnemonic, master key or WIF.
fn run_inline_key(key: &str, options: &WalletOptions) -> Result<RunReport> {
    std::fs::create_dir_all(&options.outdir)?;

    match detect_inline_key(key)? {
        InlineKey::Mnemonic(phrase) => {
            let parsed = mnemonic::parse(&phrase)?;
            let seed = parsed.to_seed(&options.passphrase);
            let network = effective_network(options);
            let master = ExtendedKey::master_on(&seed, network)?;

            let mut entries = Vec::new();
            derive_and_write_wallets("[key]", 1, "seed", 0, &master, options, &mut entries)?;
            write_btcpay_files(&options.outdir, &entries)?;

            Ok(RunReport {
                items: 1,
                item: "seed",
            })
        }
        InlineKey::MasterKey { master, testnet } => {
            // A testnet key always implies the testnet coin type; --testnet
            // keeps working for mainnet keys.
            let mut options = options.clone();
            let network = merge_key_network(effective_network(&options), testnet);
            options.network = network;
            options.testnet = network == Network::Testnet;

            let mut entries = Vec::new();
            derive_and_write_wallets("[key]", 1, "master", 0, &master, &options, &mut entries)?;
            write_btcpay_files(&options.outdir, &entries)?;

            Ok(RunReport {
                items: 1,
                item: "key",
            })
        }
        InlineKey::Wif { key } => {
            let network = merge_key_network(effective_network(options), !key.network.is_mainnet());
            if options.verbose {
                eprintln!("[key] wif #01  {}", network.as_str());
            }
            let file_name = write_imported_wallet(&key, &options.outdir)?;
            if options.verbose {
                eprintln!("    imported: wrote {file_name}");
            }

            Ok(RunReport {
                items: 1,
                item: "key",
            })
        }
    }
}

/// Derives every account wallet of one master key, writes the Electrum files
/// and collects the BTCPay entries.
///
/// `label` prefixes the progress lines (`[line 3]` or `[key]`), `noun` is the
/// word shown in the header (`seed` or `master`).
fn derive_and_write_wallets(
    label: &str,
    seed_counter: usize,
    noun: &str,
    seed_line: usize,
    master: &ExtendedKey,
    options: &WalletOptions,
    entries: &mut Vec<BtcpayEntry>,
) -> Result<()> {
    let wallets = derive_account_wallets_for(master, effective_network(options), options.account)?;

    if options.verbose {
        eprintln!(
            "{label} {noun} #{seed_counter:02}  fingerprint {}",
            wallets.fingerprint
        );
    }

    for account in &wallets.accounts {
        let scheme = account.scheme;
        let xprv = (!options.watch_only).then_some(account.xprv.as_str());
        let wallet =
            build_electrum_wallet(&account.xpub, xprv, &account.path, &wallets.fingerprint);
        let file_name = format!(
            "seed{seed_counter:02}_{}_bip{}.electrum.json",
            wallets.fingerprint, scheme.purpose
        );
        write_private_file(
            &options.outdir.join(&file_name),
            &json::to_string_pretty(&wallet, 4),
        )?;
        if options.verbose {
            eprintln!("    BIP{}: wrote {file_name}", scheme.purpose);
        }

        entries.push(BtcpayEntry {
            seed_line,
            seed_index: seed_counter,
            root_fingerprint: wallets.fingerprint.clone(),
            purpose: scheme.purpose,
            script_type: scheme.label,
            account_key_path: account
                .path
                .strip_prefix("m/")
                .unwrap_or(&account.path)
                .to_string(),
            extended_public_key: account.xpub.clone(),
            derivation_scheme: format!("{}{}", account.xpub, scheme.btcpay_suffix),
        });
    }

    Ok(())
}

/// An inline `--key` value, after format detection.
#[derive(Debug)]
enum InlineKey {
    /// A valid BIP39 mnemonic, normalised.
    Mnemonic(String),
    /// A BIP32 master extended private key, plus its key network.
    MasterKey { master: ExtendedKey, testnet: bool },
    /// A single WIF private key.
    Wif { key: PrivateKey },
}

/// Detects the format of an inline `--key` value.
///
/// Mnemonics are checked first (case/whitespace normalised), then extended
/// private keys, then WIF strings.
///
/// # Errors
/// Returns [`GenError::Usage`] with a print-ready message when the text is
/// none of the three supported formats, or when it looks like an extended key
/// but is invalid (wrong kind, not a master key, unknown version).
fn detect_inline_key(text: &str) -> Result<InlineKey> {
    let normalized = normalize_mnemonic(text);
    if mnemonic::parse(&normalized).is_ok() {
        return Ok(InlineKey::Mnemonic(normalized));
    }

    if let Some((master, testnet)) = parse_master_key(text)? {
        return Ok(InlineKey::MasterKey { master, testnet });
    }

    if let Ok(key) = PrivateKey::from_wif(text.trim()) {
        return Ok(InlineKey::Wif { key });
    }

    Err(GenError::Usage(
        "Error: unrecognized key format; expected a BIP39 mnemonic, a BIP32 \
         master private key (xprv...) or a WIF private key. If you passed a \
         mnemonic, check the words and checksum."
            .to_string(),
    ))
}

/// Parses a BIP32 master extended *private* key.
///
/// Accepts every SLIP-132 private prefix (`xprv`, `yprv`, `zprv`, `tprv`,
/// `uprv`, `vprv`); the version bytes are normalised and the key network is
/// reported alongside the node.
///
/// Returns `Ok(None)` when the text does not decode to a 78-byte extended key
/// at all, so detection can fall through to the other formats.
///
/// # Errors
/// Returns [`GenError::Usage`] with a print-ready message when the text is an
/// extended *public* key, has an unknown version prefix or is not a master
/// key (depth 0).
fn parse_master_key(text: &str) -> Result<Option<(ExtendedKey, bool)>> {
    let data = match bs58::decode(text.trim()).with_check(None).into_vec() {
        Ok(data) => data,
        Err(_) => return Ok(None),
    };
    if data.len() != 78 {
        return Ok(None);
    }

    // The text decodes to extended-key length, so every problem below is fatal.
    let preview: String = text.trim().chars().take(8).collect();
    let version: [u8; 4] = data[0..4].try_into().expect("length checked above");
    const PRIVATE_MAINNET: [[u8; 4]; 3] = [
        [0x04, 0x88, 0xAD, 0xE4], // xprv
        [0x04, 0x9D, 0x78, 0x78], // yprv
        [0x04, 0xB2, 0x43, 0x0C], // zprv
    ];
    const PRIVATE_TESTNET: [[u8; 4]; 3] = [
        [0x04, 0x35, 0x83, 0x94], // tprv
        [0x04, 0x4A, 0x4E, 0x28], // uprv
        [0x04, 0x5F, 0x18, 0xBC], // vprv
    ];
    const PUBLIC: [[u8; 4]; 6] = [
        [0x04, 0x88, 0xB2, 0x1E], // xpub
        [0x04, 0x9D, 0x7C, 0xB2], // ypub
        [0x04, 0xB2, 0x47, 0x46], // zpub
        [0x04, 0x35, 0x87, 0xCF], // tpub
        [0x04, 0x4A, 0x52, 0x62], // upub
        [0x04, 0x5F, 0x1C, 0xF6], // vpub
    ];

    if PUBLIC.contains(&version) {
        return Err(GenError::Usage(format!(
            "Error: '{preview}...' is an extended public key; supply the \
             matching extended private key (xprv...)."
        )));
    }
    let private_testnet = PRIVATE_TESTNET.contains(&version);
    if !(private_testnet || PRIVATE_MAINNET.contains(&version)) {
        return Err(GenError::Usage(format!(
            "Error: unknown extended key version prefix of '{preview}...'."
        )));
    }
    if data[4] != 0 {
        return Err(GenError::Usage(format!(
            "Error: not a master key (depth {}); supply the BIP32 root key.",
            data[4]
        )));
    }

    let mut payload = [0u8; 78];
    payload.copy_from_slice(&data);
    payload[0..4].copy_from_slice(&PRIVATE_MAINNET[0]);
    let inner = Xpriv::decode(&payload).map_err(|e| GenError::InvalidKey(e.to_string()))?;

    Ok(Some((ExtendedKey::from_xpriv(inner), private_testnet)))
}

/// Reads the seed file, mirroring the Python missing-file error message.
fn read_seed_file(path: &Path) -> Result<String> {
    if !path.is_file() {
        return Err(GenError::Usage(format!(
            "Error: input file '{}' not found.",
            path.display()
        )));
    }
    Ok(std::fs::read_to_string(path)?)
}

/// Returns `(line_number, mnemonic)` for each non-empty, non-comment line,
/// with whitespace and case normalised like the Python original.
fn read_mnemonics(content: &str) -> Vec<(usize, String)> {
    content
        .lines()
        .enumerate()
        .filter_map(|(index, raw)| {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            Some((index + 1, normalize_mnemonic(line)))
        })
        .collect()
}

/// Lowercases and collapses internal whitespace of a mnemonic line.
fn normalize_mnemonic(line: &str) -> String {
    line.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Resolves the network from the dedicated option and the legacy `--testnet`
/// flag.
fn effective_network(options: &WalletOptions) -> Network {
    if options.testnet {
        Network::Testnet
    } else {
        options.network
    }
}

/// Lets a testnet-prefixed key imply testnet when no network was requested.
fn merge_key_network(requested: Network, key_is_testnet: bool) -> Network {
    if key_is_testnet && requested == Network::Mainnet {
        Network::Testnet
    } else {
        requested
    }
}

/// Derives the account-level mainnet/testnet wallets of one master key.
#[cfg(test)]
fn derive_account_wallets(
    master: &ExtendedKey,
    testnet: bool,
    account: u32,
) -> Result<SeedWallets> {
    let network = if testnet {
        Network::Testnet
    } else {
        Network::Mainnet
    };
    derive_account_wallets_for(master, network, account)
}

/// Derives the account-level wallets of one master key for every scheme on
/// `network`.
fn derive_account_wallets_for(
    master: &ExtendedKey,
    network: Network,
    account: u32,
) -> Result<SeedWallets> {
    let fingerprint = hex::encode(master.fingerprint());
    let coin_type = network.coin_type();

    let accounts = SCHEMES
        .iter()
        .map(|scheme| {
            let path = [
                PathElement::FixedHardened(scheme.purpose),
                PathElement::FixedHardened(coin_type),
                PathElement::FixedHardened(account),
            ];
            let node = master.derive_path(&path)?;
            let version = if network.is_mainnet() {
                scheme.mainnet_version
            } else {
                scheme.testnet_version
            };
            Ok(DerivedAccount {
                scheme,
                xprv: node.to_extended_private(version),
                xpub: node.to_extended_public(version),
                path: render_path(&path, None),
            })
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(SeedWallets {
        fingerprint,
        accounts,
    })
}

/// One entry of the BTCPay Server import data (public data only).
#[derive(Debug, Clone, Serialize)]
pub struct BtcpayEntry {
    /// The line number the seed came from, one based.
    pub seed_line: usize,
    /// The one based seed counter, matching the Electrum file names.
    pub seed_index: usize,
    /// The master fingerprint, hex encoded.
    pub root_fingerprint: String,
    /// The BIP purpose, for example `84`.
    pub purpose: u32,
    /// Human readable script type.
    pub script_type: &'static str,
    /// The account key path without the leading `m/`.
    pub account_key_path: String,
    /// The account extended public key.
    pub extended_public_key: String,
    /// The extended public key plus the BTCPay type suffix.
    pub derivation_scheme: String,
}

/// The `keystore` block of an Electrum standard wallet file.
#[derive(Debug, Serialize)]
struct ElectrumKeystore<'a> {
    r#type: &'static str,
    xpub: &'a str,
    derivation: &'a str,
    root_fingerprint: &'a str,
    pw_hash_version: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    xprv: Option<&'a str>,
}

/// An Electrum standard wallet file.
#[derive(Debug, Serialize)]
struct ElectrumWallet<'a> {
    keystore: ElectrumKeystore<'a>,
    wallet_type: &'static str,
    use_encryption: bool,
    seed_version: u32,
    stored_height: u32,
}

/// Builds an Electrum standard-wallet structure, best effort like the Python.
fn build_electrum_wallet<'a>(
    xpub: &'a str,
    xprv: Option<&'a str>,
    derivation: &'a str,
    fingerprint: &'a str,
) -> ElectrumWallet<'a> {
    ElectrumWallet {
        keystore: ElectrumKeystore {
            r#type: "bip32",
            xpub,
            derivation,
            root_fingerprint: fingerprint,
            pw_hash_version: 1,
            xprv,
        },
        wallet_type: "standard",
        use_encryption: false,
        seed_version: SEED_VERSION,
        stored_height: 0,
    }
}

/// Writes `btcpay-import.json` and `btcpay-import.txt` into `outdir`.
fn write_btcpay_files(outdir: &Path, entries: &[BtcpayEntry]) -> Result<()> {
    let json = json::to_string_pretty(&entries, 4);
    std::fs::write(outdir.join("btcpay-import.json"), json)?;
    std::fs::write(outdir.join("btcpay-import.txt"), btcpay_text(entries))?;
    Ok(())
}

/// Renders the human readable BTCPay import instructions.
fn btcpay_text(entries: &[BtcpayEntry]) -> String {
    let mut lines = vec![
        "BTCPay Server import data".to_string(),
        "Store settings -> Wallet -> Connect an existing wallet -> Enter extended public key"
            .to_string(),
        "Paste 'Derivation scheme'; optionally fill in fingerprint and account key path."
            .to_string(),
        String::new(),
    ];

    for entry in entries {
        lines.push(format!(
            "Seed #{:02} (file line {}) - BIP{} {}",
            entry.seed_index, entry.seed_line, entry.purpose, entry.script_type
        ));
        lines.push(format!("  Derivation scheme : {}", entry.derivation_scheme));
        lines.push(format!("  Root fingerprint  : {}", entry.root_fingerprint));
        lines.push(format!("  Account key path  : {}", entry.account_key_path));
        lines.push(String::new());
    }

    lines.join("\n")
}

/// The `keystore` block of an Electrum imported-wallet file.
///
/// Mirrors Electrum's `Imported_KeyStore.dump()`: `keypairs` maps the hex
/// public key to its WIF private key.
#[derive(Debug, Serialize)]
struct ImportedKeystore {
    r#type: &'static str,
    keypairs: BTreeMap<String, String>,
    pw_hash_version: u8,
}

/// An Electrum imported-wallet file for a single WIF private key.
#[derive(Debug, Serialize)]
struct ImportedWallet {
    keystore: ImportedKeystore,
    wallet_type: &'static str,
    use_encryption: bool,
    seed_version: u32,
    stored_height: u32,
}

/// Writes the Electrum imported-wallet file for a WIF private key.
///
/// The keypair entry mirrors what Electrum itself stores when a WIF is
/// imported: the hex public key (compressed or not, matching the WIF) mapped
/// to the WIF string.
fn write_imported_wallet(key: &PrivateKey, outdir: &Path) -> Result<String> {
    let public_key = key.public_key(&bitcoin::secp256k1::Secp256k1::new());
    let address = Address::p2pkh(public_key, key.network);

    let mut keypairs = BTreeMap::new();
    keypairs.insert(public_key.to_string(), key.to_wif());

    let wallet = ImportedWallet {
        keystore: ImportedKeystore {
            r#type: "imported",
            keypairs,
            pw_hash_version: 1,
        },
        wallet_type: "standard",
        use_encryption: false,
        seed_version: SEED_VERSION,
        stored_height: 0,
    };

    let file_name = format!("imported_{address}.electrum.json");
    write_private_file(
        &outdir.join(&file_name),
        &json::to_string_pretty(&wallet, 4),
    )?;
    Ok(file_name)
}

/// Writes a file readable only by the current user (where supported).
fn write_private_file(path: &Path, content: &str) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(content.as_bytes())?;
    }

    #[cfg(not(unix))]
    std::fs::write(path, content)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The well known public test mnemonic.
    const PHRASE: &str = crate::mnemonic::DEFAULT_MNEMONIC;

    /// The BIP32 test vector 1 seed, whose master key is used to exercise the
    /// extended-key input format.
    const SEED_BYTES: [u8; 16] = [
        0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E,
        0x0F,
    ];

    /// The BIP84 Electrum file the Python original writes for `PHRASE`.
    const GOLDEN_BIP84_ELECTRUM: &str = r#"{
    "keystore": {
        "type": "bip32",
        "xpub": "zpub6rFR7y4Q2AijBEqTUquhVz398htDFrtymD9xYYfG1m4wAcvPhXNfE3EfH1r1ADqtfSdVCToUG868RvUUkgDKf31mGDtKsAYz2oz2AGutZYs",
        "derivation": "m/84'/0'/0'",
        "root_fingerprint": "73c5da0a",
        "pw_hash_version": 1,
        "xprv": "zprvAdG4iTXWBoARxkkzNpNh8r6Qag3irQB8PzEMkAFeTRXxHpbF9z4QgEvBRmfvqWvGp42t42nvgGpNgYSJA9iefm1yYNZKEm7z6qUWCroSQnE"
    },
    "wallet_type": "standard",
    "use_encryption": false,
    "seed_version": 52,
    "stored_height": 0
}"#;

    /// The BIP84 Electrum file for `PHRASE` with `--watch-only`.
    const GOLDEN_BIP84_WATCH_ONLY: &str = r#"{
    "keystore": {
        "type": "bip32",
        "xpub": "zpub6rFR7y4Q2AijBEqTUquhVz398htDFrtymD9xYYfG1m4wAcvPhXNfE3EfH1r1ADqtfSdVCToUG868RvUUkgDKf31mGDtKsAYz2oz2AGutZYs",
        "derivation": "m/84'/0'/0'",
        "root_fingerprint": "73c5da0a",
        "pw_hash_version": 1
    },
    "wallet_type": "standard",
    "use_encryption": false,
    "seed_version": 52,
    "stored_height": 0
}"#;

    /// The account extended keys of `PHRASE` produced by the Python original.
    const GOLDEN_MAINNET: [(&str, &str, &str); 3] = [
        (
            "xprv9xpXFhFpqdQK3TmytPBqXtGSwS3DLjojFhTGht8gwAAii8py5X6pxeBnQ6ehJiyJ6nDjWGJfZ95WxByFXVkDxHXrqu53WCRGypk2ttuqncb",
            "xpub6BosfCnifzxcFwrSzQiqu2DBVTshkCXacvNsWGYJVVhhawA7d4R5WSWGFNbi8Aw6ZRc1brxMyWMzG3DSSSSoekkudhUd9yLb6qx39T9nMdj",
            "m/44'/0'/0'",
        ),
        (
            "yprvAHwhK6RbpuS3dgCYHM5jc2ZvEKd7Bi61u9FVhYMpgMSuZS613T1xxQeKTffhrHY79hZ5PsskBjcc6C2V7DrnsMsNaGDaWev3GLRQRgV7hxF",
            "ypub6Ww3ibxVfGzLrAH1PNcjyAWenMTbbAosGNB6VvmSEgytSER9azLDWCxoJwW7Ke7icmizBMXrzBx9979FfaHxHcrArf3zbeJJJUZPf663zsP",
            "m/49'/0'/0'",
        ),
        (
            "zprvAdG4iTXWBoARxkkzNpNh8r6Qag3irQB8PzEMkAFeTRXxHpbF9z4QgEvBRmfvqWvGp42t42nvgGpNgYSJA9iefm1yYNZKEm7z6qUWCroSQnE",
            "zpub6rFR7y4Q2AijBEqTUquhVz398htDFrtymD9xYYfG1m4wAcvPhXNfE3EfH1r1ADqtfSdVCToUG868RvUUkgDKf31mGDtKsAYz2oz2AGutZYs",
            "m/84'/0'/0'",
        ),
    ];

    /// The account extended keys of `PHRASE` with `--testnet`.
    const GOLDEN_TESTNET: [(&str, &str, &str); 3] = [
        (
            "tprv8fPDJN9UQqg6pFsQsrVxTwHZmXLvHpfGGcsCA9rtnatUgVtBKxhtFeqiyaYKSWydunKpjhvgJf6PwTwgirwuCbFq8YKgpQiaVJf3JCrNmkR",
            "tpubDC5FSnBiZDMmhiuCmWAYsLwgLYrrT9rAqvTySfuCCrgsWz8wxMXUS9Tb9iVMvcRbvFcAHGkMD5Kx8koh4GquNGNTfohfk7pgjhaPCdXpoba",
            "m/44'/1'/0'",
        ),
        (
            "uprv91G7gZkzehuMVxDJTYE6tLivdF8e4rvzSu1LFfKw3b2Qx1Aj8vpoFnHdfUZ3hmi9jsvPifmZ24RTN2KhwB8BfMLTVqaBReibyaFFcTP1s9n",
            "upub5EFU65HtV5TeiSHmZZm7FUffBGy8UKeqp7vw43jYbvZPpoVsgU93oac7Wk3u6moKegAEWtGNF8DehrnHtv21XXEMYRUocHqguyjknFHYfgY",
            "m/49'/1'/0'",
        ),
        (
            "vprv9K7GLAaERuM58PVvbk1sMo7wzVCoPwzZpVXLRBmum93gL5pSqQCAAvZjtmz93nnnYMr9i2FwG2fqrwYLRgJmDDwFjGiamGsbRMJ5Y6siJ8H",
            "vpub5Y6cjg78GGuNLsaPhmYsiw4gYX3HoQiRBiSwDaBXKUafCt9bNwWQiitDk5VZ5BVxYnQdwoTyXSs2JHRPAgjAvtbBrf8ZhDYe2jWAqvZVnsc",
            "m/84'/1'/0'",
        ),
    ];

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().copied().map(String::from).collect()
    }

    fn seed_for(phrase: &str, passphrase: &str) -> Vec<u8> {
        mnemonic::seed(phrase, passphrase)
            .expect("valid mnemonic")
            .to_vec()
    }

    fn master_for(phrase: &str, passphrase: &str) -> ExtendedKey {
        ExtendedKey::master(&seed_for(phrase, passphrase)).expect("valid seed")
    }

    fn assert_golden(golden: &[(&str, &str, &str); 3], wallets: &SeedWallets) {
        assert_eq!(wallets.accounts.len(), golden.len());
        for ((xprv, xpub, path), account) in golden.iter().zip(&wallets.accounts) {
            assert_eq!(account.xprv, *xprv, "xprv for {path}");
            assert_eq!(account.xpub, *xpub, "xpub for {path}");
            assert_eq!(account.path, *path, "path");
        }
    }

    #[test]
    fn derives_the_mainnet_account_keys_of_the_reference_output() {
        let master = master_for(PHRASE, "");
        let wallets = derive_account_wallets(&master, false, 0).expect("derives");

        assert_eq!(wallets.fingerprint, "73c5da0a");
        assert_golden(&GOLDEN_MAINNET, &wallets);
    }

    #[test]
    fn derives_the_testnet_account_keys_of_the_reference_output() {
        let master = master_for(PHRASE, "");
        let wallets = derive_account_wallets(&master, true, 0).expect("derives");

        assert_eq!(wallets.fingerprint, "73c5da0a");
        assert_golden(&GOLDEN_TESTNET, &wallets);
    }

    #[test]
    fn honours_the_account_index() {
        let master = master_for(PHRASE, "");
        let wallets = derive_account_wallets(&master, false, 1).expect("derives");

        assert_eq!(wallets.accounts[0].path, "m/44'/0'/1'");
        assert_eq!(
            wallets.accounts[0].xpub,
            "xpub6BosfCnifzxcJJ1wYuntGJfF2zPJkDeG9ELNHcKNjezuea4tumswN9sH1psMdSVqCMoJC21Bv8usSeqSP4Sp1tLzW7aY59fGn9GCYzx5UTo"
        );
    }

    #[test]
    fn honours_the_bip39_passphrase() {
        let master = master_for(PHRASE, "secret");
        let wallets = derive_account_wallets(&master, false, 0).expect("derives");

        assert_eq!(wallets.fingerprint, "d0695ba2");
        assert_eq!(
            wallets.accounts[0].xpub,
            "xpub6D5KsPCx93fvtt3RKw3VE7c6DAC9gVMGhmKT7dgSuA6RyoSWex1woWY83Xx7MQ4S3TDSLKpdwckHcPgn5kfkgnU1SS9ryv2cNuWBUYzrMwx"
        );
    }

    #[test]
    fn renders_the_electrum_wallet_like_the_python_original() {
        let account = &derive_account_wallets(&master_for(PHRASE, ""), false, 0)
            .expect("derives")
            .accounts[2];
        let wallet = build_electrum_wallet(
            &account.xpub,
            Some(&account.xprv),
            &account.path,
            "73c5da0a",
        );

        assert_eq!(json::to_string_pretty(&wallet, 4), GOLDEN_BIP84_ELECTRUM);
    }

    #[test]
    fn omits_the_xprv_for_watch_only_wallets() {
        let account = &derive_account_wallets(&master_for(PHRASE, ""), false, 0)
            .expect("derives")
            .accounts[2];
        let wallet = build_electrum_wallet(&account.xpub, None, &account.path, "73c5da0a");

        assert_eq!(json::to_string_pretty(&wallet, 4), GOLDEN_BIP84_WATCH_ONLY);
    }

    #[test]
    fn read_mnemonics_skips_blank_and_comment_lines_and_normalises() {
        let content = "\n# a comment\n  ABANDON\tabandon  dog  \n\n\t  \nanother  PHRASE\n";

        let read = read_mnemonics(content);

        assert_eq!(
            read,
            vec![
                (3, "abandon abandon dog".to_string()),
                (6, "another phrase".to_string())
            ]
        );
    }

    #[test]
    fn btcpay_text_matches_the_python_layout() {
        let entry = BtcpayEntry {
            seed_line: 1,
            seed_index: 1,
            root_fingerprint: "73c5da0a".to_string(),
            purpose: 44,
            script_type: "legacy (P2PKH)",
            account_key_path: "44'/0'/0'".to_string(),
            extended_public_key: "XPUB".to_string(),
            derivation_scheme: "XPUB-[legacy]".to_string(),
        };

        assert_eq!(
            btcpay_text(&[entry]),
            "BTCPay Server import data\n\
             Store settings -> Wallet -> Connect an existing wallet -> Enter extended public key\n\
             Paste 'Derivation scheme'; optionally fill in fingerprint and account key path.\n\
             \n\
             Seed #01 (file line 1) - BIP44 legacy (P2PKH)\n  \
             Derivation scheme : XPUB-[legacy]\n  \
             Root fingerprint  : 73c5da0a\n  \
             Account key path  : 44'/0'/0'\n"
        );
    }

    #[test]
    fn missing_input_file_reports_the_python_error_message() {
        let options = WalletOptions {
            input: PathBuf::from("does-not-exist.txt"),
            ..WalletOptions::default()
        };

        let error = run(&options).expect_err("missing file");

        assert_eq!(
            error.to_string(),
            "Error: input file 'does-not-exist.txt' not found."
        );
    }

    #[test]
    fn reports_no_valid_seeds_for_an_empty_seed_file() {
        let dir = temp_dir("empty");
        std::fs::write(dir.join("seeds.txt"), "# nothing here\n\n").expect("write");
        let options = WalletOptions {
            input: dir.join("seeds.txt"),
            outdir: dir.join("wallets"),
            ..WalletOptions::default()
        };

        let error = run(&options).expect_err("no seeds");

        assert_eq!(error.to_string(), "No valid seeds found, nothing written.");
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn writes_the_reference_output_files_end_to_end() {
        let dir = temp_dir("mainnet");
        std::fs::write(
            dir.join("seeds.txt"),
            "# leading comment\n\n\
             abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about\n\
             abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about\n\
             abandon abandon abandon\n",
        )
        .expect("write");
        let options = WalletOptions {
            input: dir.join("seeds.txt"),
            outdir: dir.join("wallets"),
            ..WalletOptions::default()
        };

        let report = run(&options).expect("runs");

        // The comment, blank line and invalid mnemonic are skipped; the
        // duplicate seed is reported and counted once.
        assert_eq!(report.items, 1);
        assert_eq!(report.item, "seed");

        let wallets = dir.join("wallets");
        let bip84 = std::fs::read_to_string(wallets.join("seed01_73c5da0a_bip84.electrum.json"))
            .expect("bip84 file");
        assert_eq!(bip84, GOLDEN_BIP84_ELECTRUM);

        for purpose in [44, 49, 84] {
            let path = wallets.join(format!("seed01_73c5da0a_bip{purpose}.electrum.json"));
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(&path)
                    .expect("metadata")
                    .permissions()
                    .mode();
                assert_eq!(mode & 0o777, 0o600, "mode of {path:?}");
            }
        }

        let entries = std::fs::read_to_string(wallets.join("btcpay-import.txt")).expect("txt");
        assert!(entries.contains("Seed #01 (file line 3) - BIP44 legacy (P2PKH)"));
        assert!(entries.ends_with("  Account key path  : 84'/0'/0'\n"));
        assert!(!wallets.join("seed01_73c5da0a_bip86.electrum.json").exists());
        assert!(!entries.contains("BIP86"));
        assert!(!entries.contains("taproot"));

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn testnet_run_writes_testnet_version_keys() {
        let dir = temp_dir("testnet");
        std::fs::write(dir.join("seeds.txt"), format!("{PHRASE}\n")).expect("write");
        let options = WalletOptions {
            input: dir.join("seeds.txt"),
            outdir: dir.join("wallets"),
            testnet: true,
            ..WalletOptions::default()
        };

        run(&options).expect("runs");

        let bip44 =
            std::fs::read_to_string(dir.join("wallets/seed01_73c5da0a_bip44.electrum.json"))
                .expect("bip44 file");
        assert!(bip44.contains("tpubDC5FSnBiZDMmhiuCmWAYsLwgLYrrT9rAqvTySfuCCrgsWz8wxMXUS9Tb9iVMvcRbvFcAHGkMD5Kx8koh4GquNGNTfohfk7pgjhaPCdXpoba"));
        assert!(bip44.contains("m/44'/1'/0'"));

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn parses_the_default_options() {
        let options = parse_args("gen-electrum-wallets", &[]).expect("parses");

        assert_eq!(options, WalletOptions::default());
    }

    #[test]
    fn inline_mnemonic_writes_the_reference_wallet_files() {
        let dir = temp_dir("inline-mnemonic");
        let options = WalletOptions {
            key: Some(PHRASE.to_string()),
            outdir: dir.join("wallets"),
            ..WalletOptions::default()
        };

        let report = run(&options).expect("runs");

        assert_eq!(
            report,
            RunReport {
                items: 1,
                item: "seed"
            }
        );

        let bip84 =
            std::fs::read_to_string(dir.join("wallets/seed01_73c5da0a_bip84.electrum.json"))
                .expect("bip84 file");
        assert_eq!(bip84, GOLDEN_BIP84_ELECTRUM);

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn inline_master_key_derives_the_same_accounts_as_its_seed() {
        // BIP32 test vector 1 master key.
        let key = "xprv9s21ZrQH143K3QTDL4LXw2F7HEK3wJUD2nW2nRk4stbPy6cq3jPPqjiChkVvvNKmPGJxWUtg6LnF5kejMRNNU3TGtRBeJgk33yuGBxrMPHi";

        let InlineKey::MasterKey { master, testnet } =
            detect_inline_key(key).expect("detects master key")
        else {
            panic!("expected a master key");
        };
        assert!(!testnet);

        let expected = ExtendedKey::master(&SEED_BYTES).expect("valid seed");
        let wallets = derive_account_wallets(&master, false, 0).expect("derives");
        let reference = derive_account_wallets(&expected, false, 0).expect("derives");

        assert_eq!(wallets.fingerprint, reference.fingerprint);
        for (account, expected) in wallets.accounts.iter().zip(&reference.accounts) {
            assert_eq!(account.xprv, expected.xprv);
            assert_eq!(account.xpub, expected.xpub);
            assert_eq!(account.path, expected.path);
        }
    }

    #[test]
    fn accepts_every_slip132_private_prefix_as_master_key() {
        let root = ExtendedKey::master(&SEED_BYTES).expect("valid seed");

        for (version, testnet) in [
            (KeyVersion::Xpub, false),
            (KeyVersion::Ypub, false),
            (KeyVersion::Zpub, false),
            (KeyVersion::Tpub, true),
            (KeyVersion::Upub, true),
            (KeyVersion::Vpub, true),
        ] {
            let serialized = root.to_extended_private(version);
            let InlineKey::MasterKey {
                master,
                testnet: found,
            } = detect_inline_key(&serialized).expect("detects master key")
            else {
                panic!("expected a master key for {serialized}");
            };

            assert_eq!(
                master.to_extended_private(KeyVersion::Xpub),
                root.to_extended_private(KeyVersion::Xpub),
                "round trip through {serialized}"
            );
            assert_eq!(found, testnet, "network inferred from {serialized}");
        }
    }

    #[test]
    fn rejects_an_account_level_extended_key() {
        let root = ExtendedKey::master(&SEED_BYTES).expect("valid seed");
        let account_key = root
            .derive_path(&[
                PathElement::FixedHardened(84),
                PathElement::FixedHardened(0),
                PathElement::FixedHardened(0),
            ])
            .expect("derives")
            .to_extended_private(KeyVersion::Xpub);

        let error = parse_master_key(&account_key).expect_err("not a master key");

        assert!(
            error.to_string().contains("not a master key (depth 3)"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn rejects_an_extended_public_key_as_master_key() {
        let root = ExtendedKey::master(&SEED_BYTES).expect("valid seed");
        let xpub = root.to_extended_public(KeyVersion::Xpub);

        let error = parse_master_key(&xpub).expect_err("public key");

        assert!(
            error.to_string().contains("extended public key"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn rejects_an_unrecognized_inline_key() {
        let error = detect_inline_key("hello world").expect_err("unrecognized");

        assert!(
            error.to_string().contains("unrecognized key format"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn wif_compressed_writes_the_electrum_imported_wallet() {
        let dir = temp_dir("wif-compressed");
        let options = WalletOptions {
            key: Some("KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn".to_string()),
            outdir: dir.join("wallets"),
            ..WalletOptions::default()
        };

        let report = run(&options).expect("runs");

        assert_eq!(
            report,
            RunReport {
                items: 1,
                item: "key"
            }
        );

        let file = dir.join("wallets/imported_1BgGZ9tcN4rm9KBzDn7KprQz87SZ26SAMH.electrum.json");
        let content = std::fs::read_to_string(&file).expect("imported file");
        assert_eq!(
            content,
            "{\n    \"keystore\": {\n        \"type\": \"imported\",\n        \
             \"keypairs\": {\n            \
             \"0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798\": \
             \"KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn\"\n        },\n        \
             \"pw_hash_version\": 1\n    },\n    \"wallet_type\": \"standard\",\n    \
             \"use_encryption\": false,\n    \"seed_version\": 52,\n    \
             \"stored_height\": 0\n}"
        );

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn wif_uncompressed_uses_the_uncompressed_address_and_pubkey() {
        let dir = temp_dir("wif-uncompressed");
        let options = WalletOptions {
            key: Some("5HpHagT65TZzG1PH3CSu63k8DbpvD8s5ip4nEB3kEsreAnchuDf".to_string()),
            outdir: dir.join("wallets"),
            ..WalletOptions::default()
        };

        run(&options).expect("runs");

        let file = dir.join("wallets/imported_1EHNa6Q4Jz2uvNExL497mE43ikXhwF6kZm.electrum.json");
        let content = std::fs::read_to_string(&file).expect("imported file");
        assert!(content.contains("\"0479be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798483ada7726a3c4655da4fbfc0e1108a8fd17b448a68554199c47d08ffb10d4b8\""));
        assert!(content.contains("\"5HpHagT65TZzG1PH3CSu63k8DbpvD8s5ip4nEB3kEsreAnchuDf\""));

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn key_and_input_flags_are_mutually_exclusive() {
        let outcome = parse_args(
            "gen-electrum-wallets",
            &args(&[
                "--input",
                "seeds.txt",
                "--key",
                "KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn",
            ]),
        );

        assert!(matches!(
            outcome,
            Err(CliError::Invalid(message))
                if message == "argument --key: not allowed with argument --input"
        ));
    }

    #[test]
    fn parses_the_key_flag_in_both_forms() {
        let options = parse_args(
            "gen-electrum-wallets",
            &args(&[
                "--key",
                "KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn",
            ]),
        )
        .expect("parses");
        assert_eq!(
            options.key.as_deref(),
            Some("KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn")
        );

        let options = parse_args("gen-electrum-wallets", &args(&["--key=abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"]))
            .expect("parses");
        assert!(options.key.as_deref().expect("key").starts_with("abandon"));
    }

    #[test]
    fn parses_values_flags_and_their_equals_forms() {
        let options = parse_args(
            "gen-electrum-wallets",
            &args(&[
                "--input",
                "seeds.txt",
                "--outdir=out",
                "--passphrase",
                "secret words",
                "--account=2",
                "--testnet",
                "--watch-only",
            ]),
        )
        .expect("parses");

        assert_eq!(options.input, PathBuf::from("seeds.txt"));
        assert_eq!(options.outdir, PathBuf::from("out"));
        assert_eq!(options.passphrase, "secret words");
        assert_eq!(options.account, 2);
        assert!(options.testnet);
        assert!(options.watch_only);
    }

    #[test]
    fn rejects_an_unknown_flag() {
        assert!(matches!(
            parse_args("gen-electrum-wallets", &args(&["--watchonly"])),
            Err(CliError::Invalid(message)) if message == "unrecognized arguments: --watchonly"
        ));
    }

    #[test]
    fn rejects_a_missing_flag_value() {
        assert!(matches!(
            parse_args("gen-electrum-wallets", &args(&["--input"])),
            Err(CliError::Invalid(message)) if message == "argument --input: expected one argument"
        ));
    }

    #[test]
    fn rejects_a_non_numeric_account() {
        assert!(matches!(
            parse_args("gen-electrum-wallets", &args(&["--account", "x"])),
            Err(CliError::Invalid(message))
                if message == "argument --account: invalid int value: 'x'"
        ));
    }

    #[test]
    fn help_is_returned_for_the_help_flag() {
        let outcome = parse_args("gen-electrum-wallets", &args(&["--help"]));

        assert!(
            matches!(outcome, Err(CliError::Help(text)) if text.contains("usage: gen-electrum-wallets"))
        );
    }

    /// Creates a fresh temporary directory for an end to end test.
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("btcx_wallets_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }
}
