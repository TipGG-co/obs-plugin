# TipGG for OBS Studio

[![Latest release](https://img.shields.io/github/v/release/TipGG-co/obs-plugin?include_prereleases&label=release)](https://github.com/TipGG-co/obs-plugin/releases)
[![OBS Studio 31 or later](https://img.shields.io/badge/OBS_Studio-31%2B-302E31?logo=obsstudio&logoColor=white)](https://obsproject.com)
[![macOS and Windows](https://img.shields.io/badge/platform-macOS_%7C_Windows-555)](#requirements)
[![Written in Rust](https://img.shields.io/badge/Rust-2024-B7410E?logo=rust&logoColor=white)](https://rust-lang.org)
[![License: GPL-2.0-or-later](https://img.shields.io/badge/license-GPL--2.0--or--later-blue)](LICENSE)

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

A widget marked "No link yet" needs a link from [Stream Studio](https://tipgg.co/dashboard/studio) on TipGG first.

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

Lost a computer or shared something by mistake? Remove the device on TipGG under [Integrations](https://tipgg.co/dashboard/integrations) to sign it out.

## License

Copyright (C) 2026 TipGG

This program is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License, version 2 or (at your option) any later version. See [LICENSE](LICENSE). It comes with no warranty.
