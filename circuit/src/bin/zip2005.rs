//! `zip2005` — offline verifier for the hash-only layer of ZIP 2005's recovery statement.
//!
//! Three subcommands, no dependencies, no network, no keys:
//!
//! ```text
//! zip2005 statement <claim.json>              print the statement digest
//! zip2005 check <claim.json> <witness.json>   re-execute the layer-H check
//! zip2005 vectors <zip2005_vectors.json>      verify the generator's output against this build
//! zip2005 fixture <dir>                       write the shared synthetic note as two JSON files
//! ```
//!
//! **What `check` is, exactly.** It re-runs `recover::check`: the note's `rcm` binds its own
//! five fields, the `(ρ, cm★x)` leaf is at the claimed index under the claimed anchor, and the
//! path's direction bits agree with the index. It is *native re-execution with a public
//! witness* — anyone who runs it sees the whole note. It is **not** a zero-knowledge proof and
//! it must not be described as one: there is no AIR for this relation yet, so there is no
//! STARK to emit, and a subcommand called `prove` would be a lie in the help text.
//!
//! It is still the right tool for three jobs today: pinning the wire format, letting a second
//! party confirm a claim without trusting our binary, and giving the future prover a fixed
//! statement to commit to (`statement` and `witness_commitment` are the values a proof will
//! carry).
//!
//! Exit codes: `0` ok, `1` the claim does not verify, `2` usage or malformed input.

use std::process::ExitCode;

use hcmtrail_circuit::encoding::{
    encode_public_inputs, encode_witness, hex_decode_32, hex_decode_64, hex_encode,
    statement_digest, witness_commitment,
};
use hcmtrail_circuit::fixture::{claim_json, synthetic_note, witness_json};
use hcmtrail_circuit::minijson::{self, Value};
use hcmtrail_circuit::recover::{check, PublicInputs, Witness};
use hcmtrail_circuit::vectors::check_vectors;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("statement") => match args.get(1) {
            Some(path) => statement(path),
            None => usage("statement takes a claim file"),
        },
        Some("check") => match (args.get(1), args.get(2)) {
            (Some(claim), Some(witness)) => check_cmd(claim, witness),
            _ => usage("check takes a claim file and a witness file"),
        },
        Some("vectors") => match args.get(1) {
            Some(path) => vectors(path),
            None => usage("vectors takes the generator's JSON file"),
        },
        Some("fixture") => match args.get(1) {
            Some(dir) => fixture(dir),
            None => usage("fixture takes an output directory"),
        },
        Some("help" | "--help" | "-h") | None => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => usage(&format!("unknown subcommand {other:?}")),
    }
}

const USAGE: &str = "\
zip2005 — offline verifier for the hash-only layer of the ZIP 2005 recovery statement

  zip2005 statement <claim.json>              print the statement digest of a claim
  zip2005 check <claim.json> <witness.json>   re-execute the layer-H check
  zip2005 vectors <zip2005_vectors.json>      verify the Python generator against this build
  zip2005 fixture <dir>                       write the shared synthetic note (claim + witness)

claim.json   {\"anchor\": <128 hex>, \"rk\": <64 hex>, \"nf\": <64 hex>}
witness.json {\"rseed\",\"g_d\",\"pk_d\",\"v\",\"rho\",\"psi\",\"rcm\",\"cm\",\"index\",
              \"path\": [{\"sibling\": <128 hex>, \"right\": <bool>}, ... 32 entries]}

This is native re-execution with a public witness, not a zero-knowledge proof: the AIR for
this relation does not exist yet, so there is no STARK to emit. Exit codes: 0 ok, 1 rejected,
2 usage or malformed input.
";

fn usage(message: &str) -> ExitCode {
    eprintln!("zip2005: {message}\n\n{USAGE}");
    ExitCode::from(2)
}

fn read_json(path: &str) -> Result<Value, ExitCode> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        eprintln!("zip2005: cannot read {path}: {e}");
        ExitCode::from(2)
    })?;
    minijson::parse(&text).map_err(|e| {
        eprintln!("zip2005: {path} is not valid JSON: {e}");
        ExitCode::from(2)
    })
}

fn field_str<'a>(value: &'a Value, path: &str, key: &str) -> Result<&'a str, ExitCode> {
    value.str_at(key).ok_or_else(|| {
        eprintln!("zip2005: {path} has no string field {key:?}");
        ExitCode::from(2)
    })
}

fn parse_claim(path: &str) -> Result<PublicInputs, ExitCode> {
    let value = read_json(path)?;
    let anchor = hex_decode_64(field_str(&value, path, "anchor")?).map_err(|e| {
        eprintln!("zip2005: {path}: anchor: {e}");
        ExitCode::from(2)
    })?;
    let rk = hex_decode_32(field_str(&value, path, "rk")?).map_err(|e| {
        eprintln!("zip2005: {path}: rk: {e}");
        ExitCode::from(2)
    })?;
    let nf = hex_decode_32(field_str(&value, path, "nf")?).map_err(|e| {
        eprintln!("zip2005: {path}: nf: {e}");
        ExitCode::from(2)
    })?;
    Ok(PublicInputs { anchor, rk, nf })
}

fn parse_witness(path: &str) -> Result<Witness, ExitCode> {
    let value = read_json(path)?;
    let bad = |what: String| {
        eprintln!("zip2005: {path}: {what}");
        ExitCode::from(2)
    };

    let rseed = hex_decode_32(field_str(&value, path, "rseed")?).map_err(|e| bad(e.to_string()))?;
    let g_d = hex_decode_32(field_str(&value, path, "g_d")?).map_err(|e| bad(e.to_string()))?;
    let pk_d = hex_decode_32(field_str(&value, path, "pk_d")?).map_err(|e| bad(e.to_string()))?;
    let rho = hex_decode_32(field_str(&value, path, "rho")?).map_err(|e| bad(e.to_string()))?;
    let psi = hex_decode_32(field_str(&value, path, "psi")?).map_err(|e| bad(e.to_string()))?;
    let cm = hex_decode_32(field_str(&value, path, "cm")?).map_err(|e| bad(e.to_string()))?;
    let rcm_text = field_str(&value, path, "rcm")?;
    let rcm_bytes = hcmtrail_circuit::encoding::hex_decode(rcm_text).map_err(|e| bad(e.to_string()))?;
    let rcm: [u8; 64] = rcm_bytes
        .try_into()
        .map_err(|v: Vec<u8>| bad(format!("rcm: expected 64 bytes, got {}", v.len())))?;
    let v = value.u64_at("v").ok_or_else(|| bad("missing integer field \"v\"".to_owned()))?;
    let index = value
        .usize_at("index")
        .ok_or_else(|| bad("missing integer field \"index\"".to_owned()))?;

    let path_values = value
        .get("path")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("missing array field \"path\"".to_owned()))?;
    let mut merkle_path = Vec::with_capacity(path_values.len());
    for (level, element) in path_values.iter().enumerate() {
        let sibling_text = element
            .str_at("sibling")
            .ok_or_else(|| bad(format!("path[{level}]: missing \"sibling\"")))?;
        let sibling = hex_decode_64(sibling_text).map_err(|e| bad(format!("path[{level}]: {e}")))?;
        let right = element
            .get("right")
            .and_then(Value::as_bool)
            .ok_or_else(|| bad(format!("path[{level}]: missing boolean \"right\"")))?;
        merkle_path.push((sibling, right));
    }

    Ok(Witness { rseed, g_d, pk_d, v, rho, psi, rcm, cm, index, path: merkle_path })
}

fn statement(path: &str) -> ExitCode {
    let pi = match parse_claim(path) {
        Ok(pi) => pi,
        Err(code) => return code,
    };
    let digest = statement_digest(&pi);
    let encoded = encode_public_inputs(&pi);
    println!("{{");
    println!("  \"statement_digest\": \"{}\",", hex_encode(&digest));
    println!("  \"public_inputs_hex\": \"{}\",", hex_encode(&encoded));
    println!("  \"public_inputs_len\": {},", encoded.len());
    println!("  \"anchor\": \"{}\",", hex_encode(&pi.anchor));
    println!("  \"rk\": \"{}\",", hex_encode(&pi.rk));
    println!("  \"nf\": \"{}\"", hex_encode(&pi.nf));
    println!("}}");
    ExitCode::SUCCESS
}

fn check_cmd(claim_path: &str, witness_path: &str) -> ExitCode {
    let pi = match parse_claim(claim_path) {
        Ok(pi) => pi,
        Err(code) => return code,
    };
    let witness = match parse_witness(witness_path) {
        Ok(w) => w,
        Err(code) => return code,
    };

    let statement = statement_digest(&pi);
    let commitment = witness_commitment(&witness);
    let encoded_len = encode_witness(&witness).len();

    match check(&pi, &witness) {
        Ok(verified) => {
            println!("{{");
            println!("  \"layer\": \"H\",");
            println!("  \"proof_system\": \"none\",");
            println!("  \"method\": \"native re-execution with a public witness\",");
            println!("  \"verified\": true,");
            println!("  \"statement_digest\": \"{}\",", hex_encode(&statement));
            println!("  \"witness_commitment\": \"{}\",", hex_encode(&commitment));
            println!("  \"witness_bytes\": {encoded_len},");
            println!("  \"anchor\": \"{}\",", hex_encode(&verified.anchor));
            println!("  \"rcm\": \"{}\",", hex_encode(&verified.rcm));
            println!(
                "  \"rcm_scalar\": \"{}\",",
                verified.rcm_scalar.iter().rev().map(|l| format!("{l:016x}")).collect::<String>()
            );
            println!("  \"leaf_data\": \"{}\",", hex_encode(&verified.leaf_data));
            println!("  \"unchecked_public_inputs\": [\"rk\", \"nf\"],");
            println!("  \"assumptions\": [");
            for (i, assumption) in verified.assumptions().iter().enumerate() {
                let comma = if i + 1 == verified.assumptions().len() { "" } else { "," };
                println!("    \"{assumption:?}\"{comma}");
            }
            println!("  ]");
            println!("}}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("{{");
            println!("  \"layer\": \"H\",");
            println!("  \"proof_system\": \"none\",");
            println!("  \"verified\": false,");
            println!("  \"statement_digest\": \"{}\",", hex_encode(&statement));
            println!("  \"witness_commitment\": \"{}\",", hex_encode(&commitment));
            println!("  \"error\": \"{error:?}\"");
            println!("}}");
            ExitCode::from(1)
        }
    }
}

/// Write the shared synthetic note to `<dir>/claim.json` and `<dir>/witness.json`.
///
/// This exists so that harnesses in other languages run on the *same* bytes as this crate,
/// rather than on a re-implementation of the fixture. `circuit/tools/wasm_parity.mjs` is that
/// harness and it is the reason the subcommand is not test-only.
fn fixture(dir: &str) -> ExitCode {
    let (pi, witness) = synthetic_note();
    let claim_path = std::path::Path::new(dir).join("claim.json");
    let witness_path = std::path::Path::new(dir).join("witness.json");
    if let Err(e) = std::fs::create_dir_all(dir) {
        eprintln!("zip2005: cannot create {dir}: {e}");
        return ExitCode::from(2);
    }
    for (path, body) in [(&claim_path, claim_json(&pi)), (&witness_path, witness_json(&witness))] {
        if let Err(e) = std::fs::write(path, body) {
            eprintln!("zip2005: cannot write {}: {e}", path.display());
            return ExitCode::from(2);
        }
    }
    println!("{{");
    println!("  \"claim\": \"{}\",", claim_path.display());
    println!("  \"witness\": \"{}\",", witness_path.display());
    println!("  \"statement_digest\": \"{}\",", hex_encode(&statement_digest(&pi)));
    println!("  \"witness_commitment\": \"{}\"", hex_encode(&witness_commitment(&witness)));
    println!("}}");
    ExitCode::SUCCESS
}

fn vectors(path: &str) -> ExitCode {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("zip2005: cannot read {path}: {e}");
            return ExitCode::from(2);
        }
    };
    match check_vectors(&text) {
        Ok(report) => {
            println!("{{");
            println!("  \"ok\": true,");
            println!("  \"notes\": {},", report.notes);
            println!("  \"checks\": {},", report.checks);
            println!("  \"root\": \"{}\"", hex_encode(&report.root));
            println!("}}");
            ExitCode::SUCCESS
        }
        Err(failures) => {
            println!("{{");
            println!("  \"ok\": false,");
            println!("  \"failures\": [");
            for (i, failure) in failures.iter().enumerate() {
                let comma = if i + 1 == failures.len() { "" } else { "," };
                println!("    \"{failure}\"{comma}");
            }
            println!("  ]");
            println!("}}");
            ExitCode::from(1)
        }
    }
}
