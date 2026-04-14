// src/lib.rs
// License: Apache-2.0 (disclaimer at bottom of file)
use aloecrypt_core::dsa_api::*;
use aloecrypt_core::kem_api::*;
use aloecrypt_core::password_api::*;
use aloecrypt_core::pkdf_api::*;
use aloecrypt_core::rng_api::*;

include!(concat!(env!("OUT_DIR"), "/plugin.rs"));

#[plugin_fn]
pub fn rng_api___aloerng__next8(input: Vec<u8>) -> FnResult<Vec<u8>> {
    let mut offset: usize = 0;
    let mut instance = *AloeRng::ref_from_bytes(&input[offset..offset + 56]).unwrap();
    offset += 56;
    let mut buf = [0u8; 1];
    instance._fill_bytes(&mut buf);
    let result = AloeRngU8Result {
        _self: instance,
        next: buf[0],
    };
    Ok(zerocopy::IntoBytes::as_bytes(&result).to_vec())
}

#[plugin_fn]
pub fn rng_api___aloerng__next32(input: Vec<u8>) -> FnResult<Vec<u8>> {
    let mut offset: usize = 0;
    let mut instance = *AloeRng::ref_from_bytes(&input[offset..offset + 56]).unwrap();
    offset += 56;
    let mut buf = [0u8; 4];
    instance._fill_bytes(&mut buf);
    let result = AloeRngU32Result {
        _self: instance,
        next: u32::from_le_bytes(buf),
    };
    Ok(zerocopy::IntoBytes::as_bytes(&result).to_vec())
}

#[plugin_fn]
pub fn rng_api___aloerng__next64(input: Vec<u8>) -> FnResult<Vec<u8>> {
    let mut offset: usize = 0;
    let mut instance = *AloeRng::ref_from_bytes(&input[offset..offset + 56]).unwrap();
    offset += 56;
    let mut buf = [0u8; 8];
    instance._fill_bytes(&mut buf);
    let result = AloeRngU64Result {
        _self: instance,
        next: u64::from_le_bytes(buf),
    };
    Ok(zerocopy::IntoBytes::as_bytes(&result).to_vec())
}

#[plugin_fn]
pub fn rng_api___aloerng__next128(input: Vec<u8>) -> FnResult<Vec<u8>> {
    let mut offset: usize = 0;
    let mut instance = *AloeRng::ref_from_bytes(&input[offset..offset + 56]).unwrap();
    offset += 56;
    let mut buf = [0u8; 16];
    instance._fill_bytes(&mut buf);
    let result = AloeRngU128Result {
        _self: instance,
        next: u128::from_le_bytes(buf),
    };
    Ok(zerocopy::IntoBytes::as_bytes(&result).to_vec())
}
// Copyright Michael Godfrey 2026 | aloecraft.org <michael@aloecraft.org>
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an \"AS IS\" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.
