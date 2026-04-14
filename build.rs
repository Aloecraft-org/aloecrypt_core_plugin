#![allow(warnings)]

use std::collections::HashMap;
use std::fs;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Resolve sz_consts expressions like "MLDSA_44_PUBKEY_SZ + MLDSA_SEED_SZ" to numeric values.
fn resolve_sz_consts(parsed: &serde_json::Value) -> HashMap<String, usize> {
    let mut consts: HashMap<String, usize> = HashMap::new();

    // First pass: collect all sz_consts from all namespaces
    if let Some(api) = parsed.as_object() {
        for (_ns, value) in api {
            if let Some(items) = value.get("sz_consts").and_then(|v| v.as_array()) {
                for entry in items {
                    let name = entry["name"].as_str().unwrap().to_string();
                    let val_str = entry["value"].as_str().unwrap().trim().to_string();
                    // Try direct parse
                    if let Ok(n) = val_str.parse::<usize>() {
                        consts.insert(name, n);
                    }
                    // Otherwise defer (expression)
                }
            }
        }
    }

    // Second pass: resolve expressions (simple "A + B" form)
    let mut changed = true;
    while changed {
        changed = false;
        if let Some(api) = parsed.as_object() {
            for (_ns, value) in api {
                if let Some(items) = value.get("sz_consts").and_then(|v| v.as_array()) {
                    for entry in items {
                        let name = entry["name"].as_str().unwrap().to_string();
                        if consts.contains_key(&name) {
                            continue;
                        }
                        let val_str = entry["value"].as_str().unwrap().trim().to_string();
                        // Try to evaluate "A + B + C ..."
                        let parts: Vec<&str> = val_str.split('+').map(|s| s.trim()).collect();
                        let mut sum = 0usize;
                        let mut all_resolved = true;
                        for part in &parts {
                            if let Ok(n) = part.parse::<usize>() {
                                sum += n;
                            } else if let Some(&n) = consts.get(*part) {
                                sum += n;
                            } else {
                                all_resolved = false;
                                break;
                            }
                        }
                        if all_resolved {
                            consts.insert(name, sum);
                            changed = true;
                        }
                    }
                }
            }
        }
    }
    consts
}

/// Compute struct sizes from their fields.
fn compute_struct_sizes(
    parsed: &serde_json::Value,
    sz_consts: &HashMap<String, usize>,
) -> HashMap<String, usize> {
    let mut byte_alias_sizes: HashMap<String, usize> = HashMap::new();
    let mut struct_sizes: HashMap<String, usize> = HashMap::new();

    // Collect byte_alias sizes
    if let Some(api) = parsed.as_object() {
        for (_ns, value) in api {
            if let Some(items) = value.get("byte_aliases").and_then(|v| v.as_array()) {
                for entry in items {
                    let name = entry["name"].as_str().unwrap().to_string();
                    let length_expr = entry["length"].as_str().unwrap().trim().to_string();
                    if let Some(sz) = eval_size_expr(&length_expr, sz_consts, &byte_alias_sizes) {
                        byte_alias_sizes.insert(name, sz);
                    }
                }
            }
        }
    }

    // Primitive sizes
    let mut type_sizes: HashMap<String, usize> = HashMap::new();
    type_sizes.insert("u8".to_string(), 1);
    type_sizes.insert("u16".to_string(), 2);
    type_sizes.insert("u32".to_string(), 4);
    type_sizes.insert("u64".to_string(), 8);
    type_sizes.insert("u128".to_string(), 16);

    // Merge byte alias sizes
    for (k, v) in &byte_alias_sizes {
        type_sizes.insert(k.clone(), *v);
    }

    // Compute struct sizes (may need multiple passes for nested structs)
    let mut changed = true;
    while changed {
        changed = false;
        if let Some(api) = parsed.as_object() {
            for (_ns, value) in api {
                if let Some(items) = value.get("structs").and_then(|v| v.as_array()) {
                    for entry in items {
                        let name = entry["name"].as_str().unwrap().to_string();
                        if struct_sizes.contains_key(&name) {
                            continue;
                        }
                        if let Some(fields) = entry.get("fields").and_then(|f| f.as_array()) {
                            let mut total = 0usize;
                            let mut all_known = true;
                            for field in fields {
                                let ftype = field["type"].as_str().unwrap();
                                if let Some(&sz) = type_sizes.get(ftype) {
                                    total += sz;
                                } else if let Some(&sz) = struct_sizes.get(ftype) {
                                    total += sz;
                                } else {
                                    all_known = false;
                                    break;
                                }
                            }
                            if all_known {
                                struct_sizes.insert(name.clone(), total);
                                type_sizes.insert(name, total);
                                changed = true;
                            }
                        }
                    }
                }
            }
        }
    }

    // Merge byte_alias_sizes into struct_sizes for unified lookup
    for (k, v) in &byte_alias_sizes {
        struct_sizes.insert(k.clone(), *v);
    }
    for (k, v) in [("u8", 1), ("u16", 2), ("u32", 4), ("u64", 8), ("u128", 16)] {
        struct_sizes.insert(k.to_string(), v);
    }

    struct_sizes
}

fn eval_size_expr(
    expr: &str,
    sz_consts: &HashMap<String, usize>,
    alias_sizes: &HashMap<String, usize>,
) -> Option<usize> {
    let parts: Vec<&str> = expr.split('+').map(|s| s.trim()).collect();
    let mut sum = 0usize;
    for part in parts {
        if let Ok(n) = part.parse::<usize>() {
            sum += n;
        } else if let Some(&n) = sz_consts.get(part) {
            sum += n;
        } else if let Some(&n) = alias_sizes.get(part) {
            sum += n;
        } else {
            return None;
        }
    }
    Some(sum)
}

/// Check if a type is variable-length (needs length prefix in wire format)
fn is_variable_len(ty: &str) -> bool {
    ty == "&[u8]" || ty == "&str"
}

/// Check if a type is a reference to a fixed-size type like "&MlDsa44Pubkey"
fn is_fixed_ref(ty: &str) -> bool {
    ty.starts_with('&') && ty != "&[u8]" && ty != "&str" && !ty.starts_with("&mut ")
}

/// Strip leading '&' from a type string
fn strip_ref(ty: &str) -> &str {
    ty.strip_prefix('&').unwrap_or(ty)
}

/// Convert a struct/type name to lowercase for the export name
fn name_to_lower(name: &str) -> String {
    name.to_lowercase()
}

/// Build the export function name: namespace___structlower__fnname
fn export_name(namespace: &str, struct_name: &str, fn_name: &str) -> String {
    format!(
        "{}___{}__{}",
        namespace,
        name_to_lower(struct_name),
        fn_name
    )
}

/// Build the export function name for standalone functions: namespace___fnname
fn export_name_standalone(namespace: &str, fn_name: &str) -> String {
    format!("{}___{}", namespace, fn_name)
}

fn generate_plugin(jsonfile: &str, outfile: PathBuf) {
    let raw =
        fs::read_to_string(jsonfile).unwrap_or_else(|_| panic!("failed to read {}", jsonfile));
    let parsed: serde_json::Value =
        serde_json::from_str(&raw).unwrap_or_else(|_| panic!("failed to parse {}", jsonfile));

    let sz_consts = resolve_sz_consts(&parsed);
    let type_sizes = compute_struct_sizes(&parsed, &sz_consts);

    let mut out =
        File::create(&outfile).unwrap_or_else(|_| panic!("failed to create {:?}", outfile));
        // Header
    writeln!(
        out,
        "// Auto-generated Extism plugin exports from api_core.json"
    )
    .unwrap();
    writeln!(out, "// Do not edit manually.").unwrap();
    writeln!(out).unwrap();
    writeln!(out, "use extism_pdk::*;").unwrap();
    writeln!(out, "use aloecrypt_core::*;").unwrap();
    writeln!(out, "use zerocopy::{{IntoBytes, FromBytes}};").unwrap();
    writeln!(out).unwrap();

    // Helper: read a u32 LE length prefix + that many bytes from a slice at offset
    writeln!(
        out,
        r#"fn read_varlen(input: &[u8], offset: usize) -> (&[u8], usize) {{"#
    )
    .unwrap();
    writeln!(
        out,
        r#"    let len = u32::from_le_bytes(input[offset..offset+4].try_into().unwrap()) as usize;"#
    )
    .unwrap();
    writeln!(
        out,
        r#"    (&input[offset+4..offset+4+len], offset + 4 + len)"#
    )
    .unwrap();
    writeln!(out, r#"}}"#).unwrap();
    writeln!(out).unwrap();

    let api = parsed.as_object().unwrap();

    for (namespace, value) in api {
        // Build trait name -> trait definition lookup
        let mut trait_map: HashMap<String, &serde_json::Value> = HashMap::new();
        if let Some(traits) = value.get("traits").and_then(|v| v.as_array()) {
            for t in traits {
                let tname = t["name"].as_str().unwrap();
                trait_map.insert(tname.to_string(), t);
            }
        }

        // --- Generate exports for impls (trait methods on structs) ---
        if let Some(impls) = value.get("impls").and_then(|v| v.as_array()) {
            for imp in impls {
                let trait_name = imp["trait"].as_str().unwrap();
                let struct_name = imp["struct"].as_str().unwrap();

                let trait_def = match trait_map.get(trait_name) {
                    Some(t) => *t,
                    None => continue,
                };

                let functions = match trait_def.get("functions").and_then(|f| f.as_array()) {
                    Some(f) => f,
                    None => continue,
                };

                let struct_sz = type_sizes.get(struct_name);

                for func in functions {
                    let fn_name = func["name"].as_str().unwrap();
                    let has_self = func.get("instance").is_some();
                    let instance_str = func.get("instance").and_then(|v| v.as_str()).unwrap_or("");
                    let is_mut_self = instance_str.contains("&mut self");

                    let return_type = func.get("return").and_then(|v| v.as_str());

                    let params = func
                        .get("params")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default();

                    let ename = export_name(namespace, struct_name, fn_name);

                    writeln!(out, "#[plugin_fn]").unwrap();
                    writeln!(
                        out,
                        "pub fn {ename}(input: Vec<u8>) -> FnResult<Vec<u8>> {{"
                    )
                    .unwrap();

                    let mut offset_var = "    let mut offset: usize = 0;".to_string();
                    writeln!(out, "{}", offset_var).unwrap();

                    // If has &self or &mut self, deserialize the struct from the front
                    if has_self {
                        let ssz = struct_sz
                            .unwrap_or_else(|| panic!("Unknown size for struct {}", struct_name));
                        if is_mut_self {
                            writeln!(
                                out,
                                "    let mut instance = *{struct_name}::ref_from_bytes(&input[offset..offset+{ssz}]).unwrap();"
                            )
                            .unwrap();
                        } else {
                            writeln!(
                                out,
                                "    let instance = {struct_name}::ref_from_bytes(&input[offset..offset+{ssz}]).unwrap();"
                            )
                            .unwrap();
                        }
                        writeln!(out, "    offset += {};", ssz).unwrap();
                    }

                    // Deserialize remaining params
                    for param in &params {
                        let pname = param["name"].as_str().unwrap();
                        let ptype = param["type"].as_str().unwrap().trim();

                        if is_variable_len(ptype) {
                            writeln!(
                                out,
                                "    let ({pname}, new_offset) = read_varlen(&input, offset);"
                            )
                            .unwrap();
                            writeln!(out, "    offset = new_offset;").unwrap();
                            if ptype == "&str" {
                                writeln!(
                                    out,
                                    "    let {pname} = core::str::from_utf8({pname}).unwrap();"
                                )
                                .unwrap();
                            }
                        } else if is_fixed_ref(ptype) {
                            let inner = strip_ref(ptype);
                            let psz = type_sizes
                                .get(inner)
                                .unwrap_or_else(|| panic!("Unknown size for type {}", inner));
                            writeln!(
                                out,
                                "    let {pname}_arr: &{inner} = input[offset..offset+{psz}].try_into().unwrap();"
                            )
                            .unwrap();
                            writeln!(out, "    offset += {};", psz).unwrap();
                            // For &TypeAlias where TypeAlias = [u8; N], try_into works.
                            // For &Struct, we need ref_from_bytes.
                            // Byte aliases are [u8; N] so try_into is fine.
                        } else {
                            // Value type (passed by value): u32, u64, byte arrays, structs
                            let psz = type_sizes
                                .get(ptype)
                                .unwrap_or_else(|| panic!("Unknown size for type {}", ptype));
                            match ptype {
                                "u8" => {
                                    writeln!(out, "    let {pname}: u8 = input[offset];").unwrap();
                                    writeln!(out, "    offset += 1;").unwrap();
                                }
                                "u16" => {
                                    writeln!(out, "    let {pname} = u16::from_le_bytes(input[offset..offset+2].try_into().unwrap());").unwrap();
                                    writeln!(out, "    offset += 2;").unwrap();
                                }
                                "u32" => {
                                    writeln!(out, "    let {pname} = u32::from_le_bytes(input[offset..offset+4].try_into().unwrap());").unwrap();
                                    writeln!(out, "    offset += 4;").unwrap();
                                }
                                "u64" => {
                                    writeln!(out, "    let {pname} = u64::from_le_bytes(input[offset..offset+8].try_into().unwrap());").unwrap();
                                    writeln!(out, "    offset += 8;").unwrap();
                                }
                                "u128" => {
                                    writeln!(out, "    let {pname} = u128::from_le_bytes(input[offset..offset+16].try_into().unwrap());").unwrap();
                                    writeln!(out, "    offset += 16;").unwrap();
                                }
                                _ => {
                                    // Byte alias [u8; N] passed by value
                                    writeln!(
                                        out,
                                        "    let {pname}: {ptype} = input[offset..offset+{psz}].try_into().unwrap();"
                                    )
                                    .unwrap();
                                    writeln!(out, "    offset += {};", psz).unwrap();
                                }
                            }
                        }
                    }

                    // Call the function
                    let param_names: Vec<String> = params
                        .iter()
                        .map(|p| {
                            let pname = p["name"].as_str().unwrap();
                            let ptype = p["type"].as_str().unwrap().trim();
                            if is_fixed_ref(ptype) {
                                format!("{pname}_arr")
                            } else if is_variable_len(ptype) {
                                pname.to_string()
                            } else {
                                pname.to_string()
                            }
                        })
                        .collect();
                    let args_str = param_names.join(", ");

                    if has_self {
                        // Method call on instance
                        let call_expr = if args_str.is_empty() {
                            format!("instance.{}()", fn_name)
                        } else {
                            format!("instance.{}({})", fn_name, args_str)
                        };

                        match return_type {
                            Some(rt) if rt == "bool" => {
                                writeln!(out, "    let result = {};", call_expr).unwrap();
                                writeln!(out, "    Ok(vec![if result {{ 1u8 }} else {{ 0u8 }}])")
                                    .unwrap();
                            }
                            Some(rt) if rt.starts_with('&') => {
                                // Returns a reference — use as_bytes for uniform handling
                                writeln!(out, "    let result = {};", call_expr).unwrap();
                                writeln!(
                                    out,
                                    "    Ok(zerocopy::IntoBytes::as_bytes(result).to_vec())"
                                )
                                .unwrap();
                            }
                            Some(rt) => {
                                // Returns a value type — check if it's a struct with IntoBytes or a byte alias
                                writeln!(out, "    let result = {};", call_expr).unwrap();
                                // If it's a struct, use as_bytes(); if it's a byte alias [u8;N], use .to_vec()
                                // We can check: if type_sizes has it as a struct from the JSON
                                writeln!(
                                    out,
                                    "    Ok(zerocopy::IntoBytes::as_bytes(&result).to_vec())"
                                )
                                .unwrap();
                            }
                            None => {
                                // No return value
                                writeln!(out, "    {};", call_expr).unwrap();
                                writeln!(out, "    Ok(vec![])").unwrap();
                            }
                        }
                    } else {
                        // Static method: StructName::fn_name(...)
                        let call_expr = if args_str.is_empty() {
                            format!("{}::{}()", struct_name, fn_name)
                        } else {
                            format!("{}::{}({})", struct_name, fn_name, args_str)
                        };

                        match return_type {
                            Some(rt) if rt == "Self" => {
                                writeln!(out, "    let result = {};", call_expr).unwrap();
                                writeln!(
                                    out,
                                    "    Ok(zerocopy::IntoBytes::as_bytes(&result).to_vec())"
                                )
                                .unwrap();
                            }
                            Some(rt) if rt == "bool" => {
                                writeln!(out, "    let result = {};", call_expr).unwrap();
                                writeln!(out, "    Ok(vec![if result {{ 1u8 }} else {{ 0u8 }}])")
                                    .unwrap();
                            }
                            Some(rt) if rt.starts_with('&') => {
                                writeln!(out, "    let result = {};", call_expr).unwrap();
                                writeln!(
                                    out,
                                    "    Ok(zerocopy::IntoBytes::as_bytes(result).to_vec())"
                                )
                                .unwrap();
                            }
                            Some(_rt) => {
                                writeln!(out, "    let result = {};", call_expr).unwrap();
                                writeln!(
                                    out,
                                    "    Ok(zerocopy::IntoBytes::as_bytes(&result).to_vec())"
                                )
                                .unwrap();
                            }
                            None => {
                                writeln!(out, "    {};", call_expr).unwrap();
                                writeln!(out, "    Ok(vec![])").unwrap();
                            }
                        }
                    }

                    writeln!(out, "}}").unwrap();
                    writeln!(out).unwrap();
                }
            }
        }

        // --- Generate exports for standalone functions ---
        if let Some(functions) = value.get("functions").and_then(|v| v.as_array()) {
            for func in functions {
                let fn_name = func["name"].as_str().unwrap();
                let return_type = func.get("return").and_then(|v| v.as_str());

                let params = func
                    .get("params")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();

                let ename = export_name_standalone(namespace, fn_name);

                writeln!(out, "#[plugin_fn]").unwrap();
                writeln!(
                    out,
                    "pub fn {ename}(input: Vec<u8>) -> FnResult<Vec<u8>> {{"
                )
                .unwrap();
                writeln!(out, "    let mut offset: usize = 0;").unwrap();

                // Deserialize params
                for param in &params {
                    let pname = param["name"].as_str().unwrap();
                    let ptype = param["type"].as_str().unwrap().trim();

                    if is_variable_len(ptype) {
                        writeln!(
                            out,
                            "    let ({pname}, new_offset) = read_varlen(&input, offset);"
                        )
                        .unwrap();
                        writeln!(out, "    offset = new_offset;").unwrap();
                        if ptype == "&str" {
                            writeln!(
                                out,
                                "    let {pname} = core::str::from_utf8({pname}).unwrap();"
                            )
                            .unwrap();
                        }
                    } else if is_fixed_ref(ptype) {
                        let inner = strip_ref(ptype);
                        let psz = type_sizes
                            .get(inner)
                            .unwrap_or_else(|| panic!("Unknown size for type {}", inner));
                        writeln!(
                            out,
                            "    let {pname}_arr: &{inner} = input[offset..offset+{psz}].try_into().unwrap();"
                        )
                        .unwrap();
                        writeln!(out, "    offset += {};", psz).unwrap();
                    } else {
                        let psz = type_sizes
                            .get(ptype)
                            .unwrap_or_else(|| panic!("Unknown size for type {}", ptype));
                        match ptype {
                            "u8" => {
                                writeln!(out, "    let {pname}: u8 = input[offset];").unwrap();
                                writeln!(out, "    offset += 1;").unwrap();
                            }
                            "u16" => {
                                writeln!(out, "    let {pname} = u16::from_le_bytes(input[offset..offset+2].try_into().unwrap());").unwrap();
                                writeln!(out, "    offset += 2;").unwrap();
                            }
                            "u32" => {
                                writeln!(out, "    let {pname} = u32::from_le_bytes(input[offset..offset+4].try_into().unwrap());").unwrap();
                                writeln!(out, "    offset += 4;").unwrap();
                            }
                            "u64" => {
                                writeln!(out, "    let {pname} = u64::from_le_bytes(input[offset..offset+8].try_into().unwrap());").unwrap();
                                writeln!(out, "    offset += 8;").unwrap();
                            }
                            "u128" => {
                                writeln!(out, "    let {pname} = u128::from_le_bytes(input[offset..offset+16].try_into().unwrap());").unwrap();
                                writeln!(out, "    offset += 16;").unwrap();
                            }
                            _ => {
                                writeln!(
                                    out,
                                    "    let {pname}: {ptype} = input[offset..offset+{psz}].try_into().unwrap();"
                                )
                                .unwrap();
                                writeln!(out, "    offset += {};", psz).unwrap();
                            }
                        }
                    }
                }

                // Build call
                let param_names: Vec<String> = params
                    .iter()
                    .map(|p| {
                        let pname = p["name"].as_str().unwrap();
                        let ptype = p["type"].as_str().unwrap().trim();
                        if is_fixed_ref(ptype) {
                            format!("{pname}_arr")
                        } else {
                            pname.to_string()
                        }
                    })
                    .collect();
                let args_str = param_names.join(", ");

                // Standalone functions live in the namespace module: aloecrypt_core::{namespace}::{fn_name}
                // But since lib.rs does `use aloecrypt_core::*` which re-exports modules,
                // and the functions are in e.g. hash.rs (not hash_api module), we call
                // aloecrypt_core::{impl_module}::{fn_name}
                // The impl modules are: hash, pkdf, password, dsa, kem, rng
                // The namespace is hash_api, pkdf_api, etc. Strip "_api" to get module name.
                let module_name = namespace.strip_suffix("_api").unwrap_or(namespace);

                let call_expr =
                    format!("aloecrypt_core::{}::{}({})", module_name, fn_name, args_str);

                match return_type {
                    Some(rt) if rt == "bool" => {
                        writeln!(out, "    let result = {};", call_expr).unwrap();
                        writeln!(out, "    Ok(vec![if result {{ 1u8 }} else {{ 0u8 }}])").unwrap();
                    }
                    Some(rt) if rt.starts_with('&') => {
                        writeln!(out, "    let result = {};", call_expr).unwrap();
                        writeln!(
                            out,
                            "    Ok(zerocopy::IntoBytes::as_bytes(result).to_vec())"
                        )
                        .unwrap();
                    }
                    Some(_rt) => {
                        writeln!(out, "    let result = {};", call_expr).unwrap();
                        writeln!(
                            out,
                            "    Ok(zerocopy::IntoBytes::as_bytes(&result).to_vec())"
                        )
                        .unwrap();
                    }
                    None => {
                        writeln!(out, "    {};", call_expr).unwrap();
                        writeln!(out, "    Ok(vec![])").unwrap();
                    }
                }

                writeln!(out, "}}").unwrap();
                writeln!(out).unwrap();
            }
        }
    }
}

fn main() {
    let json_path = ".dist/api_core.json";
    println!("cargo:rerun-if-changed={}", json_path);
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let out_path = Path::new(&out_dir).join("plugin.rs");
    generate_plugin(json_path, out_path);
}
