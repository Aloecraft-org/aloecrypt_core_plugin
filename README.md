# aloecrypt_core_plugin

<div align="center">

<img src="doc/icon.png" style="height:96px; width:96px;"/>

**Post-quantum cryptographic primitives with auto-generated language bindings exposed as an Extism WASM plugin**

[![GitHub](https://img.shields.io/badge/GitHub-%23121011.svg?logo=github&logoColor=white)](https://github.com/Aloecraft-org/aloecrypt_core_plugin)
[![License](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](https://opensource.org/licenses/Apache-2.0)

Implements ML-KEM (FIPS 203), ML-DSA (FIPS 204), ChaCha20-Poly1305 password encryption, SHAKE-256 key derivation, and Keccak-256 hashing.

</div>

## Wire format

All plugin calls use a packed binary wire format. Parameters are concatenated as little-endian bytes. Variable-length parameters (`&[u8]`, `&str`) are prefixed with a `u32` LE length. Instance methods prepend the serialized struct before the parameters. Return values are raw bytes.

Export naming:
- Instance/static trait methods: `{namespace}___{struct_lower}__{fn_name}`
- Standalone functions: `{namespace}___{fn_name}`

## Algorithms

| Primitive | Standard | Variants |
|-----------|----------|---------|
| ML-KEM | FIPS 203 | 512, 768, 1024 |
| ML-DSA | FIPS 204 | 44, 65, 87 |
| Symmetric encryption | ChaCha20-Poly1305 | -- |
| KDF | SHAKE-256 | -- |
| Hash / HMAC | Keccak-256 | -- |
| CSPRNG | ChaCha20 | stream-partitioned via AloeRng |

## License

Apache-2.0. Copyright Michael Godfrey [2026] | aloecraft.org [michael@aloecraft.org]