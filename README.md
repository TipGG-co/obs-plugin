# TipGG for OBS Studio

See your [TipGG](https://tipgg.co) tips inside OBS and add your overlays to a scene without copying links.

<p>
  <img src="docs/tips.png" width="360" alt="The TipGG panel listing three tips with supporter names, times, amounts and messages">
  <img src="docs/overlays.png" width="360" alt="The Overlays tab: each widget with buttons to add, hide, show or reload it">
</p>

<sub>The panel with sample data.</sub>

## What it does

- **Tips as they come in.** Confirmed tips show up in a dock beside your scenes, with the name, amount and message.
- **Overlays in one click.** Add one widget or all of them to the current scene. Each becomes a Browser Source at the widget's own size.
- **Control from the dock.** Hide, show or reload an overlay while you are live.
- **Links that stay current.** Replace a widget's link on TipGG and OBS gets the new one by itself.

The panel is in Indonesian when OBS is, and in English otherwise.

## Requirements

- OBS Studio 31 or later, with browser support
- A TipGG streamer account
- macOS (Apple silicon or Intel), or 64-bit Windows with the x64 build of OBS

## Install

Download the installer from [Releases](https://github.com/TipGG-co/obs-plugin/releases), close OBS, and open the file.

| System | File |
|---|---|
| macOS | `TipGG-OBS-macOS.pkg` |
| Windows | `TipGG-OBS-Windows.exe` |

The installers are not signed yet, so your computer warns you the first time:

- **macOS** says it cannot check the file. Click **Done**, open **System Settings › Privacy & Security**, scroll down and click **Open Anyway**.
- **Windows** may show "Windows protected your PC". Click **More info**, then **Run anyway**.

Then open OBS. If the panel is not showing, turn it on under **Docks › TipGG**.

To update, install the new version the same way. You stay signed in.

## Use

1. Click **Connect TipGG**. A TipGG page opens in your browser.
2. Check that the page shows the same code as the panel, then allow it. The page may call the plugin StreamGG, TipGG's desktop app, because both sign in the same way.
3. Open the **Overlays** tab and add the widgets you want. New ones land in the top left corner of the scene, so drag them where you want them.

A widget marked "No link yet" needs a link from Stream Studio on TipGG first.

**Tips** shows up to 100 tips and starts empty each time OBS opens. Your full history is on TipGG.

The plugin cannot skip, pause or replay an alert yet.

## Uninstall

1. Click **Disconnect** in the panel, then quit OBS.
2. On Windows, remove **TipGG for OBS Studio** under **Settings › Apps**. On macOS, delete `~/Library/Application Support/obs-studio/plugins/tipgg.plugin`.
3. Open OBS and remove TipGG under **Docks › Custom Browser Docks**.

Overlays you added stay in your scenes as normal Browser Sources.

## Privacy and security

- The plugin itself connects only to TipGG. When you connect, it sends your computer's name so you can recognise this OBS in TipGG's device list.
- Your sign-in token is stored **in plain text** in OBS's `user.ini`. Do not share that file. The token is not written to your scene collections or the OBS log.
- **Scene collections contain your overlay links**, as with any Browser Source. Anyone with a link can open that overlay, so replace your links on TipGG if you shared a collection that has them.
- **OBS logs can contain overlay links too.** When an overlay page reports an error, OBS writes the page's full address to its log. Check a log for `token=` before you upload or share it.
- The panel is served from your own computer (`127.0.0.1`) on a random port. Requests that read or change anything need a key that is new each time OBS starts.

Lost a computer or shared something by mistake? Remove the device on TipGG under Integrations to sign it out.

## Development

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

The last one needs OBS in `/Applications`. It opens an OBS window on a temporary profile and leaves your own scenes and settings alone. On Windows it runs only for a user who has never opened OBS, because it cannot use a temporary profile there.

To use another TipGG server, start OBS with `TIPGG_API_URL`, `TIPGG_WEB_URL`, `TIPGG_OVERLAY_URL` and `TIPGG_REALTIME_URL` set. Addresses must be `https`, or `http` on `localhost`.

### Build it yourself

You need a recent stable [Rust](https://rustup.rs).

- **macOS:** with Apple's command line tools (`xcode-select --install`), run `./package.sh --install` to build the plugin and put it in your OBS. `./package.sh --pkg` makes the installer; it also needs `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.
- **Windows:** run `cargo build --release` and copy `target\release\tipgg.dll` to `C:\ProgramData\obs-studio\plugins\tipgg\bin\64bit\`. [`packaging/windows.iss`](packaging/windows.iss) makes the installer.

### Release

1. Set the version in `Cargo.toml`, run `cargo check` so `Cargo.lock` follows, and push to `main`.
2. Push a tag with the same version: `git tag v1.2.3 && git push origin v1.2.3`.

GitHub Actions builds both installers, runs the plugin in a real OBS on each system, and publishes them. A version with a suffix, such as `v1.2.3-beta.1`, becomes a pre-release. To build without publishing, run the **release** workflow by hand.

## License

Copyright (C) 2026 TipGG

This program is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License, version 2 or (at your option) any later version. See [LICENSE](LICENSE). It comes with no warranty.
