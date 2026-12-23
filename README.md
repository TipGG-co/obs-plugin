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
- macOS. Windows compiles but has not been tested yet; see [Windows](#windows).

## Install

There is no ready-made download yet, so you build it yourself. You need a recent stable [Rust](https://rustup.rs) and Apple's command line tools (`xcode-select --install`). From this folder:

```sh
./package.sh --install
```

Restart OBS. If the panel is not showing, turn it on under **Docks › TipGG**.

## Use

1. Click **Connect TipGG**. A TipGG page opens in your browser.
2. Check that the page shows the same code as the panel, then allow it. The page may call the plugin StreamGG, TipGG's desktop app, because both sign in the same way.
3. Open the **Overlays** tab and add the widgets you want. New ones land in the top left corner of the scene, so drag them where you want them.

A widget marked "No link yet" needs a link from Stream Studio on TipGG first.

**Tips** shows up to 100 tips and starts empty each time OBS opens. Your full history is on TipGG.

The plugin cannot skip, pause or replay an alert yet.

## Uninstall

1. Click **Disconnect** in the panel, then quit OBS.
2. Delete `~/Library/Application Support/obs-studio/plugins/tipgg.plugin`.
3. Open OBS and remove TipGG under **Docks › Custom Browser Docks**.

Overlays you added stay in your scenes as normal Browser Sources.

## Privacy and security

- The plugin itself connects only to TipGG. When you connect, it sends your computer's name so you can recognise this OBS in TipGG's device list.
- Your sign-in token is stored **in plain text** in OBS's `user.ini`. Do not share that file. The token is not written to your scene collections or the OBS log.
- **Scene collections contain your overlay links**, as with any Browser Source. Anyone with a link can open that overlay, so replace your links on TipGG if you shared a collection that has them.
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

The last one is for macOS with OBS in `/Applications`. It opens an OBS window on a temporary profile and leaves your own scenes and settings alone.

To use another TipGG server, start OBS with `TIPGG_API_URL`, `TIPGG_WEB_URL`, `TIPGG_OVERLAY_URL` and `TIPGG_REALTIME_URL` set. Addresses must be `https`, or `http` on `localhost`.

### Windows

The code passes `cargo check` for `x86_64-pc-windows-msvc`, but nobody has built or run it on Windows yet. To try it, run `cargo build --release` and copy `target\release\tipgg.dll` to `C:\ProgramData\obs-studio\plugins\tipgg\bin\64bit\`. Reports are welcome.

### Sharing a macOS build

`package.sh` signs the plugin for your own computer only. A build for other people needs a Developer ID signature and notarization.

## License

Copyright (C) 2026 TipGG

This program is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License, version 2 or (at your option) any later version. See [LICENSE](LICENSE). It comes with no warranty.
