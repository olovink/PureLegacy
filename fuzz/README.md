# Fuzzing

libFuzzer targets for the untrusted network surface: batch decoding, login
parsing and chain verification, `Reader` primitives and RakNet datagrams.

Requires nightly Rust and [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz):

```powershell
rustup toolchain install nightly
cargo install cargo-fuzz
cd fuzz
cargo fuzz run login_verify -- -max_total_time=60
```

Targets live in `fuzz_targets/`, seed corpus in `corpus/<target>/` (committed),
crash inputs land in `artifacts/<target>/` (ignored). The `Fuzz` GitHub Actions
workflow runs every target weekly and on demand.

Notes:

- On Windows the fuzz binaries need the LLVM ASan runtime
  (`clang_rt.asan_dynamic-x86_64.dll`) on `PATH`; without it the link fails with
  unresolved `__sancov_pcs` symbols. The GitHub workflow runs on Linux, where
  the runtime ships with the Rust toolchain.
- `login_verify` performs ES384 verification, so it is much slower than the
  parsers; use a smaller `-max_total_time` when running it locally.
- `raknet_datagram` drives `RakNet::handle_datagram` with a fresh session per
  input, covering offline handshakes, ACK/NACK and frame/split parsing.
