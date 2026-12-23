# Development

For the TipGG team. The plugin uses production (`tipgg.co`, `api.tipgg.co`, `overlay.tipgg.co`) unless told otherwise.

| File | What it holds |
|---|---|
| `src/lib.rs` | The functions OBS calls |
| `src/obs.rs` | Everything that touches libobs |
| `src/session.rs` | The account, pairing and the realtime connection |
| `src/tipgg.rs` | TipGG's HTTP API |
| `src/panel.rs`, `src/panel.html` | The dock and the local server behind it |

The panel is one of OBS's custom browser docks, which is why the plugin needs neither Qt nor C++. It writes its address into OBS's dock list while plugins load, before OBS creates the docks. Networking runs on background threads; scenes and sources are only touched on OBS's UI thread.

```sh
cargo test                              # unit tests
cargo test -- --ignored                 # checks the connection to the real TipGG with a made-up token
./package.sh && python3 test/smoke.py   # runs a real OBS against a mock TipGG
```

The last one needs OBS in `/Applications`. It opens an OBS window on a temporary profile and leaves your own scenes and settings alone.

To use another TipGG server, start OBS with `TIPGG_API_URL`, `TIPGG_WEB_URL`, `TIPGG_OVERLAY_URL` and `TIPGG_REALTIME_URL` set. Addresses must be `https`, or `http` on `localhost`.

## Build it yourself

You need a recent stable [Rust](https://rustup.rs).

- **macOS:** with Apple's command line tools (`xcode-select --install`), run `./package.sh --install` to build the plugin and put it in your OBS.
- **Windows:** run `cargo build --release` and copy `target\release\tipgg.dll` to `C:\ProgramData\obs-studio\plugins\tipgg\bin\64bit\`.

## Release

A Mac builds both installers. Once:

```sh
brew install mingw-w64 makensis gh
rustup target add aarch64-apple-darwin x86_64-apple-darwin x86_64-pc-windows-gnu
```

Then, for each version:

1. Set the version in `Cargo.toml`, run `cargo check` so `Cargo.lock` follows, and commit.
2. Run the smoke test above.
3. Run `./release.sh`. It runs the unit tests, builds both installers, pushes `main` and publishes them as a GitHub release. A version with a suffix, such as `1.2.3-beta.1`, becomes a pre-release.

To build the installers without publishing, run `./package.sh --installers`.
