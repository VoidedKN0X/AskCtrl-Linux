# AskCtrl for Linux phones

[![Tests](https://github.com/VoidedKN0X/AskCtrl-Linux/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/VoidedKN0X/AskCtrl-Linux/actions/workflows/ci.yml)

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
  through fprintd, lock again after 0/1/5/15/60 minutes or at restart, "Forgot PIN?" deletes the
  chats), theme System/Light/Dark/Black, **Colour from wallpaper** (the phone's accent colour, on by
  default), Reduce transparency, settings **backup and restore** (JSON: settings, servers, prices,
  instructions and projects; never keys or chats), You page, haptics.
- `.desktop` actions **New chat**, **Projects**, **Usage**; opens images, PDFs and text files.

## What you enter on the first run

1. Open **You (top right) > Providers and API keys** (or the button on the empty Chats tab).
2. **Anthropic (Claude)**: paste your API key (`sk-ant-…`) and tap ✓. Optionally **Test the
   connection** (lists the models, costs nothing). Likewise **OpenAI** (`sk-…`).
3. For a server of your own: **Add a server**, its address with `/v1`
   (`http://127.0.0.1:11434/v1` for Ollama on the phone, `https://openrouter.ai/api/v1` for
   OpenRouter), and a key only if it needs one.
4. Optionally pick a **Default model** in Settings (Claude Opus 5.5 is the default), and write
   **About you**.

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
tar xzf AskCtrl-Linux-1.0.0-aarch64-alpine.tar.gz && cd AskCtrl-Linux-1.0.0-aarch64-alpine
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

## Licence

GPL-3.0-only.

## Not possible on Phosh

**Voice input** isn't included: the only local speech-to-text in the series is whisper.cpp inside
RecorderCtrl, which has no way for another app to ask it for a transcript (`--record-for` only
returns the audio file), and building whisper.cpp and a model into AskCtrl would make it many times
bigger; use the on-screen keyboard (or dictate in RecorderCtrl and paste the transcript).
**Taking a photo from the composer**: Phosh's file chooser (the portal) can't open the camera, so
take the photo with the camera app first and attach it from the file chooser. **Voice mode,
image generation, artifacts/canvas, memory across chats and syncing with claude.ai or
chatgpt.com** belong to the subscription apps and accounts, not to the APIs AskCtrl uses (and the
subscriptions can't be used through an API key). **A share sheet**: Phosh has none, so "Share"
copies the chat as Markdown or exports a file. **Being the default app** for a file type makes no
sense for a chat client (it opens files only to attach them), so there is no "Use as default"
row; it is offered in "Open with" for images, PDFs and text. **Hiding from screenshots and the app
switcher** (Android's secure flag) doesn't exist on Phosh. Answers keep coming in while AskCtrl is
open in the background, but not after you close it.

Building from source and testing: see [DEVELOPMENT.md](DEVELOPMENT.md).
