# AskCtrl for Linux phones

[![Tests](https://github.com/VoidedKN0X/AskCtrl-Linux/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/VoidedKN0X/AskCtrl-Linux/actions/workflows/ci.yml) [![Latest release](https://img.shields.io/github/v/release/VoidedKN0X/AskCtrl-Linux?label=release)](https://github.com/VoidedKN0X/AskCtrl-Linux/releases/latest) [![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)

A native AI chat client for Linux phones (postmarketOS / Alpine, aarch64, Phosh), in Rust with
GTK4/libadwaita: talk to **Claude** (Anthropic), **OpenAI's models**, or **any OpenAI-compatible
server** (Ollama, OpenRouter, llama.cpp, vLLM, LM Studio…) with your own API keys. A member of the
Ctrl series, in the Ctrl Tonal look with its own warm stone colour (`#D6D3D1`), in English, Dutch,
French and German.

AskCtrl uses the providers' **APIs**, which are billed per token by Anthropic and OpenAI
separately from a Claude Pro/Max or ChatGPT Plus subscription. You need an API key from
[console.anthropic.com](https://console.anthropic.com/settings/keys) and/or
[platform.openai.com](https://platform.openai.com/api-keys) (with credit on the account), or a
server of your own.

## Screenshots

<p>
  <img src="data/screenshots/1-chats.png" width="200" alt="Chats, pinned and grouped by day">
  <img src="data/screenshots/2-chat.png" width="200" alt="An answer with formatting and its cost">
  <img src="data/screenshots/3-table-and-maths.png" width="200" alt="Tables and maths in answers">
</p>

## Features

- **Chats** like the official apps: a list with search (titles and every message), pinned chats
  first, then by day; rename, pin, move to a project, export, delete.
- **New chat with a model picker per chat**: Claude Opus 5.5 (default), Sonnet 5.5, Haiku 5.5,
  Fable 5.2 and older Claude models; GPT-6.3 Astra, GPT-6.2 Sol, GPT-6.1 Terra, GPT-6 Luna; the
  models your servers have; or any model id you type. The lists can be fetched from the providers
  (`GET /v1/models`), with list prices shown.
- **Streaming answers** with **Stop**, **Regenerate** (also with another model), **editing an
  earlier message into a new branch** and **‹ 1/2 ›** arrows to flip between branches (the
  conversation is a tree, nothing is thrown away), **copy** a message, **select text**.
- **Markdown**: headings, bold/italic/strike, inline code, links, bullet, numbered and task lists
  (nested), quotes, tables (scroll sideways), rules, and **code blocks with syntax colours** (Rust,
  C-family, JavaScript/TypeScript, Python, shell, SQL, JSON/YAML/TOML, HTML/XML, CSS, Lua, Ruby…)
  and a copy button. **Maths** (`$…$`, `$$…$$`, `\(…\)`, `\[…\]`) is shown simply in Unicode
  (α², ∑ₙ₌₁^∞, √x, a/b, ℝ…); tap a formula to see its TeX.
- **Thinking**: Claude's adaptive thinking with an effort level (low … max) and OpenAI's reasoning
  effort; a summary of the reasoning is shown folded above the answer ("Show thinking"). Older
  Claude models get a thinking budget in tokens.
- **Web search** per chat (Claude's web search tool, OpenAI's web search tool), with the query
  shown while it searches and the sources as chips under the answer.
- **Attachments**: images (JPEG, PNG, GIF, WebP; larger than 1568 px are scaled down first, as the
  models don't see more), PDFs (up to 30 MB) and text files (code, CSV, Markdown, up to 1 MB), from
  the file chooser; or open files with AskCtrl ("Open with", `askctrl FILE…`).
- **Projects**: chats grouped with their own instructions (a system prompt) and their own model.
- **Custom instructions** ("About you") for every chat.
- **Share**: copy a chat as Markdown, or export it to a `.md` file.
- **Usage and cost counter** per provider and model, this month or all time, from the usage
  fields of every answer (input, output, cached tokens, cache writes, searches), at list prices;
  every answer shows its own tokens and cost. Set your own price for other models (OpenRouter…).
- **Prompt caching** for Claude (long chats cost much less), and **refusal fallbacks** (when a
  Claude model declines, another one answers, and the answer says so).
- **Settings**: default provider and model, maximum length, temperature (OpenAI and compatible
  servers; Claude's current models take none), thinking effort, show thinking, older Claude
  thinking budget, web search for new chats, caching, fallbacks, Enter sends, prices, the API
  addresses (for a gateway or proxy).
- **Offline history, encrypted at rest**: chats, projects and attachments are stored on the phone
  sealed with AES-256-GCM under a random key kept only in the keyring.
- **API keys only in the keyring** (gnome-keyring via the Secret Service), never in a file, never
  logged, only sent to their own provider. "Test the connection" checks a key for free.
- The Ctrl series' standard parts: **app lock** (PIN with PBKDF2 and a keyring pepper, fingerprint
  through fprintd, lock again after 0/1/5/15/60 minutes or at restart, "Forgot PIN?" erases
  everything AskCtrl keeps here, after the phone's password), theme System/Light/Dark/Black, **Colour from wallpaper** (the phone's accent colour, on by
  default), Reduce transparency, settings **backup and restore** (JSON: settings, servers, prices,
  instructions and projects; never keys or chats), You page.
- **Short vibrations** when you switch tabs, flip a switch, send a message, change to another version of
  an answer or type your PIN; a firmer one after a wrong PIN. They follow the phone's own feedback
  setting (feedbackd): on silent nothing vibrates. The app has no switch of its own for them.
- `.desktop` actions **New chat**, **Projects**, **Usage**; opens images, PDFs and text files.

## Install

**With apk (recommended).** Add the [Ctrl apk repository](https://github.com/VoidedKN0X/ctrl-apk) to the phone once (three commands, in its README), then:

```sh
sudo apk add askctrl
```

It installs in `/usr` with everything it needs, and updates with the rest of the system (`sudo apk upgrade`, or GNOME Software's updates).

**Or by hand, from a release:**

On the phone:

```sh
sudo apk add gtk4.0 libadwaita gnome-keyring
tar xzf AskCtrl-Linux-<version>-aarch64-alpine.tar.gz && cd AskCtrl-Linux-<version>-aarch64-alpine
sh install.sh
```

All three are on a Phosh phone already. Optional: `fprintd` for fingerprint unlock.

## Built by GitHub

**Built by GitHub, not on a personal computer.** Releases are built by [GitHub Actions](.github/workflows/ci.yml)
from the code in this repository, natively on aarch64 in Alpine edge, after the tests pass; the job that
builds has no secrets and the job that publishes runs none of the app's code.

**Check a download.** Compare `sha256sum AskCtrl-Linux-<version>-aarch64-alpine.tar.gz` with the SHA-256 in
the release notes, and check where it was built with the [GitHub CLI](https://cli.github.com/):
`gh attestation verify AskCtrl-Linux-<version>-aarch64-alpine.tar.gz -R VoidedKN0X/AskCtrl-Linux --signer-workflow VoidedKN0X/ctrl-apk/.github/workflows/app-release.yml`
(the release workflow is shared by all Ctrl apps and lives in the Ctrl apk repository).

## What you enter on the first run

1. Open **You (top right) > Providers and API keys** (or the button on the empty Chats tab).
2. **Anthropic (Claude)**: paste your API key (`sk-ant-…`) and tap ✓. Optionally **Test the
   connection** (lists the models, costs nothing). Likewise **OpenAI** (`sk-…`).
3. For a server of your own: **Add a server**, its address with `/v1`
   (`http://127.0.0.1:11434/v1` for Ollama on the phone, `https://openrouter.ai/api/v1` for
   OpenRouter), and a key only if it needs one. Plain `http://` only works for this phone and your home network; an address on the internet needs `https://`.
4. Optionally pick a **Default model** in Settings (Claude Opus 5.5 is the default), and write
   **About you**.

## Privacy

AskCtrl has no server of its own and no analytics. It only talks to:

- **the provider of the chat's model** (Anthropic, OpenAI or the server you added), with your key: the
  chat, its attachments, the project's instructions and your "About you"

Nothing else is contacted. The links on the You page and the links you tap open in your browser.

## Security

Found a security problem? Please don't open a public issue: [report it privately](https://github.com/VoidedKN0X/AskCtrl-Linux/security/advisories/new). [SECURITY.md](SECURITY.md) says what counts, which versions get fixes and how releases are built and protected.

## Not possible on Phosh

**Voice input** isn't included: the only local speech-to-text in the series is whisper.cpp inside
RecorderCtrl, which has no way for another app to ask it for a transcript (`--record-for` only
returns the audio file), and building whisper.cpp and a model into AskCtrl would make it many times
bigger; use the on-screen keyboard (or dictate in RecorderCtrl and paste the transcript).
**Taking a photo from the composer**: Phosh's file chooser (the portal) can't open the camera. With
[CameraCtrl](https://github.com/VoidedKN0X/CameraCtrl-Linux) installed, the + menu has **Take a photo**: it
opens CameraCtrl's viewfinder for one photo, which goes into the message and nowhere else (not into
your photo library). Without CameraCtrl, take the photo with a camera app first and attach it from the
file chooser. **Voice mode,
image generation, artifacts/canvas, memory across chats and syncing with claude.ai or
chatgpt.com** belong to the subscription apps and accounts, not to the APIs AskCtrl uses (and the
subscriptions can't be used through an API key). **A share sheet**: Phosh has none, so "Share"
copies the chat as Markdown or exports a file. **Being the default app** for a file type makes no
sense for a chat client (it opens files only to attach them), so there is no "Use as default"
row; it is offered in "Open with" for images, PDFs and text. **Hiding from screenshots and the app
switcher** (Android's secure flag) doesn't exist on Phosh. Answers keep coming in while AskCtrl is
open in the background, and when you close it halfway an answer: it then finishes that answer without
a window, saves it, tells you with a notification (without any of its text) and ends.

Building from source and testing: see [DEVELOPMENT.md](DEVELOPMENT.md).

## Support the project

AskCtrl is free and open source. If it's useful to you, you can support development on [GitHub Sponsors](https://github.com/sponsors/VoidedKN0X). Bugs and ideas are welcome in the [issue tracker](https://github.com/VoidedKN0X/AskCtrl-Linux/issues). Starring the repo helps too.

## The Ctrl series

Native apps for self-hosted services and everyday tools, all with the same design. Most of them exist for Android and for Linux phones (postmarketOS / Phosh). The Android apps install from their Releases page or the [CtrlF-Droid](https://github.com/VoidedKN0X/CtrlF-Droid) F-Droid repo, the Linux apps with apk from the [Ctrl apk repository](https://github.com/VoidedKN0X/ctrl-apk).

| App | What it's for | Android | Linux |
| --- | --- | --- | --- |
| AdCtrl | Control your AdGuard Home DNS server | [AdCtrl](https://github.com/VoidedKN0X/AdCtrl) | [AdCtrl-Linux](https://github.com/VoidedKN0X/AdCtrl-Linux) |
| ArrCtrl | Radarr, Sonarr, Prowlarr, Bazarr, qBittorrent, autobrr and Cleanuparr in one app | [ArrCtrl](https://github.com/VoidedKN0X/ArrCtrl) | [ArrCtrl-Linux](https://github.com/VoidedKN0X/ArrCtrl-Linux) |
| **AskCtrl** (this app) | Chat with Claude, OpenAI and your own AI servers, with your own keys | [AskCtrl](https://github.com/VoidedKN0X/AskCtrl) | [AskCtrl-Linux](https://github.com/VoidedKN0X/AskCtrl-Linux) |
| AuthCtrl | Offline two-factor authenticator with an encrypted vault | [AuthCtrl](https://github.com/VoidedKN0X/AuthCtrl) | [AuthCtrl-Linux](https://github.com/VoidedKN0X/AuthCtrl-Linux) |
| BeamCtrl | TV remote for phones with an IR blaster | [BeamCtrl](https://github.com/VoidedKN0X/BeamCtrl) | – |
| BinCtrl | Waste collection calendar for Belgium, with reminders | [BinCtrl](https://github.com/VoidedKN0X/BinCtrl) | [BinCtrl-Linux](https://github.com/VoidedKN0X/BinCtrl-Linux) |
| CallCtrl | Phone app: dialer, call history and in-call screen | [CallCtrl](https://github.com/VoidedKN0X/CallCtrl) | – |
| CameraCtrl | Private camera with RAW (DNG) on every lens | [CameraCtrl](https://github.com/VoidedKN0X/CameraCtrl) | [CameraCtrl-Linux](https://github.com/VoidedKN0X/CameraCtrl-Linux) |
| ChatCtrl | Matrix chat client for matrix.org and self-hosted Synapse | [ChatCtrl](https://github.com/VoidedKN0X/ChatCtrl) | [ChatCtrl-Linux](https://github.com/VoidedKN0X/ChatCtrl-Linux) |
| ClockCtrl | Alarms, timers, stopwatch and world clock | [ClockCtrl](https://github.com/VoidedKN0X/ClockCtrl) | [ClockCtrl-Linux](https://github.com/VoidedKN0X/ClockCtrl-Linux) |
| ContactCtrl | Contacts: browse, edit, import and export | [ContactCtrl](https://github.com/VoidedKN0X/ContactCtrl) | – |
| CordCtrl | Unofficial, native Discord client | [CordCtrl](https://github.com/VoidedKN0X/CordCtrl) | [CordCtrl-Linux](https://github.com/VoidedKN0X/CordCtrl-Linux) |
| CraftyCtrl | Manage Minecraft servers on Crafty Controller | [CraftyCtrl](https://github.com/VoidedKN0X/CraftyCtrl) | [CraftyCtrl-Linux](https://github.com/VoidedKN0X/CraftyCtrl-Linux) |
| DateCtrl | Calendar for the calendars on your phone and your accounts | [DateCtrl](https://github.com/VoidedKN0X/DateCtrl) | [DateCtrl-Linux](https://github.com/VoidedKN0X/DateCtrl-Linux) |
| DiagCtrl | Offline phone tests and reports | [DiagCtrl](https://github.com/VoidedKN0X/DiagCtrl) | – |
| DocCtrl | Private, offline viewer for PDFs, e-books and comics | [DocCtrl](https://github.com/VoidedKN0X/DocCtrl) | [DocCtrl-Linux](https://github.com/VoidedKN0X/DocCtrl-Linux) |
| FilesCtrl | File manager with NFS, SMB, SFTP, FTP and WebDAV | [FilesCtrl](https://github.com/VoidedKN0X/FilesCtrl) | [FilesCtrl-Linux](https://github.com/VoidedKN0X/FilesCtrl-Linux) |
| FluxCtrl | Native Fluxer chat client with voice and video calls | [FluxCtrl](https://github.com/VoidedKN0X/FluxCtrl) | [FluxCtrl-Linux](https://github.com/VoidedKN0X/FluxCtrl-Linux) |
| FrigateCtrl | Watch and review your Frigate NVR cameras | [FrigateCtrl](https://github.com/VoidedKN0X/FrigateCtrl) | [FrigateCtrl-Linux](https://github.com/VoidedKN0X/FrigateCtrl-Linux) |
| GalleryCtrl | Private, offline gallery with an encrypted vault | [GalleryCtrl](https://github.com/VoidedKN0X/GalleryCtrl) | [GalleryCtrl-Linux](https://github.com/VoidedKN0X/GalleryCtrl-Linux) |
| HomeCtrl | Native app for your Home Assistant | [HomeCtrl](https://github.com/VoidedKN0X/HomeCtrl) | [HomeCtrl-Linux](https://github.com/VoidedKN0X/HomeCtrl-Linux) |
| ImmichCtrl | Photos and backup for your Immich server | [ImmichCtrl](https://github.com/VoidedKN0X/ImmichCtrl) | [ImmichCtrl-Linux](https://github.com/VoidedKN0X/ImmichCtrl-Linux) |
| JellyCtrl | Movies, shows, music and Live TV from Jellyfin | [JellyCtrl](https://github.com/VoidedKN0X/JellyCtrl) | [JellyCtrl-Linux](https://github.com/VoidedKN0X/JellyCtrl-Linux) |
| LijnCtrl | Live De Lijn bus and tram departures | [LijnCtrl](https://github.com/VoidedKN0X/LijnCtrl) | [LijnCtrl-Linux](https://github.com/VoidedKN0X/LijnCtrl-Linux) |
| LinkCtrl | Connect your phone and computer (KDE Connect) | [LinkCtrl](https://github.com/VoidedKN0X/LinkCtrl) | [LinkCtrl-Linux](https://github.com/VoidedKN0X/LinkCtrl-Linux) |
| LumenCtrl | Private, offline photo and video editor | [LumenCtrl](https://github.com/VoidedKN0X/LumenCtrl) | [LumenCtrl-Linux](https://github.com/VoidedKN0X/LumenCtrl-Linux) |
| MailCtrl | Email for Gmail and Proton Mail | [MailCtrl](https://github.com/VoidedKN0X/MailCtrl) | [MailCtrl-Linux](https://github.com/VoidedKN0X/MailCtrl-Linux) |
| MapsCtrl | Private, offline maps and navigation | [MapsCtrl](https://github.com/VoidedKN0X/MapsCtrl) | [MapsCtrl-Linux](https://github.com/VoidedKN0X/MapsCtrl-Linux) |
| MemoCtrl | Notes on your Memos server | [MemoCtrl](https://github.com/VoidedKN0X/MemoCtrl) | [MemoCtrl-Linux](https://github.com/VoidedKN0X/MemoCtrl-Linux) |
| NaviCtrl | Music player for Navidrome servers | [NaviCtrl](https://github.com/VoidedKN0X/NaviCtrl) | [NaviCtrl-Linux](https://github.com/VoidedKN0X/NaviCtrl-Linux) |
| NtfyCtrl | Shared ntfy push service for the Ctrl apps, with topics and history | – | [NtfyCtrl-Linux](https://github.com/VoidedKN0X/NtfyCtrl-Linux) |
| PaperCtrl | Scan and browse documents on Paperless-ngx | [PaperCtrl](https://github.com/VoidedKN0X/PaperCtrl) | [PaperCtrl-Linux](https://github.com/VoidedKN0X/PaperCtrl-Linux) |
| PrintCtrl | Bambu Lab printers through Bambuddy, and Spoolman spools | [PrintCtrl](https://github.com/VoidedKN0X/PrintCtrl) | [PrintCtrl-Linux](https://github.com/VoidedKN0X/PrintCtrl-Linux) |
| ProxCtrl | Manage your Proxmox VE server | [ProxCtrl](https://github.com/VoidedKN0X/ProxCtrl) | [ProxCtrl-Linux](https://github.com/VoidedKN0X/ProxCtrl-Linux) |
| RecorderCtrl | Private, offline voice recorder | [RecorderCtrl](https://github.com/VoidedKN0X/RecorderCtrl) | [RecorderCtrl-Linux](https://github.com/VoidedKN0X/RecorderCtrl-Linux) |
| ReelCtrl | Video and music player for the files on your phone and network streams | [ReelCtrl](https://github.com/VoidedKN0X/ReelCtrl) | [ReelCtrl-Linux](https://github.com/VoidedKN0X/ReelCtrl-Linux) |
| RideCtrl | Offline maintenance, fuel and mod log for your vehicles | [RideCtrl](https://github.com/VoidedKN0X/RideCtrl) | [RideCtrl-Linux](https://github.com/VoidedKN0X/RideCtrl-Linux) |
| SeerrCtrl | Request movies and shows on Seerr / Jellyseerr | [SeerrCtrl](https://github.com/VoidedKN0X/SeerrCtrl) | [SeerrCtrl-Linux](https://github.com/VoidedKN0X/SeerrCtrl-Linux) |
| SendCtrl | Send files and text to nearby devices with LocalSend | [SendCtrl](https://github.com/VoidedKN0X/SendCtrl) | [SendCtrl-Linux](https://github.com/VoidedKN0X/SendCtrl-Linux) |
| ShutterCtrl | Remote control and photo transfer for Canon cameras | [ShutterCtrl](https://github.com/VoidedKN0X/ShutterCtrl) | – |
| SkyCtrl | Weather, air quality, pollen and warnings for your places | [SkyCtrl](https://github.com/VoidedKN0X/SkyCtrl) | [SkyCtrl-Linux](https://github.com/VoidedKN0X/SkyCtrl-Linux) |
| SoundCtrl | JBL headphones and speakers, without the account | [SoundCtrl](https://github.com/VoidedKN0X/SoundCtrl) | – |
| SumCtrl | Offline calculator, unit converter and work tools | [SumCtrl](https://github.com/VoidedKN0X/SumCtrl) | [SumCtrl-Linux](https://github.com/VoidedKN0X/SumCtrl-Linux) |
| SynapseCtrl | Administer your Matrix Synapse server | [SynapseCtrl](https://github.com/VoidedKN0X/SynapseCtrl) | [SynapseCtrl-Linux](https://github.com/VoidedKN0X/SynapseCtrl-Linux) |
| TalkCtrl | Cardo intercom settings, radio and updates | [TalkCtrl](https://github.com/VoidedKN0X/TalkCtrl) | – |
| TapoCtrl | Tapo plugs, bulbs and cameras on your home network | [TapoCtrl](https://github.com/VoidedKN0X/TapoCtrl) | [TapoCtrl-Linux](https://github.com/VoidedKN0X/TapoCtrl-Linux) |
| TextCtrl | Private SMS and MMS messaging | [TextCtrl](https://github.com/VoidedKN0X/TextCtrl) | – |
| TrueCtrl | Monitor and manage your TrueNAS server | [TrueCtrl](https://github.com/VoidedKN0X/TrueCtrl) | [TrueCtrl-Linux](https://github.com/VoidedKN0X/TrueCtrl-Linux) |
| TubeCtrl | YouTube without ads, with SponsorBlock, Return YouTube Dislike and DeArrow | [TubeCtrl](https://github.com/VoidedKN0X/TubeCtrl) | [TubeCtrl-Linux](https://github.com/VoidedKN0X/TubeCtrl-Linux) |
| VaultCtrl | Bitwarden and Vaultwarden password manager | [VaultCtrl](https://github.com/VoidedKN0X/VaultCtrl) | [VaultCtrl-Linux](https://github.com/VoidedKN0X/VaultCtrl-Linux) |
| WakeCtrl | Keep the screen awake, per app or while charging | [WakeCtrl](https://github.com/VoidedKN0X/WakeCtrl) | – |
| WrtCtrl | Manage your OpenWrt router | [WrtCtrl](https://github.com/VoidedKN0X/WrtCtrl) | [WrtCtrl-Linux](https://github.com/VoidedKN0X/WrtCtrl-Linux) |

## License

GPL-3.0-only.
