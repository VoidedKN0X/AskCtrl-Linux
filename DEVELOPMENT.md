# AskCtrl for Linux phones: development

Notes for building and testing AskCtrl. For what the app does and how to install it, see README.md.

## Build

Cross-compiled on a PC for aarch64 musl (never on the phone):

```sh
scripts/make-sysroot.sh                 # once: an Alpine aarch64 sysroot with GTK and libadwaita
scripts/build-phone.sh --release        # target/aarch64-unknown-linux-musl/release/askctrl
scripts/make-release.sh                 # the tarball with install.sh
PHONE=user@phone scripts/install-phone.sh
cargo test                              # stream parsers, Markdown, TeX, code colours, the mock server
python3 -I scripts/i18n.py table .      # translations (0 missing)
python3 -I scripts/make-icon.py data/icons/com.vknxworks.AskCtrl.png
```

### Testing without API keys

`scripts/mock-server.py` (Python, standard library) stands in for the providers on 127.0.0.1,
with the exact SSE event types of Claude's Messages API, OpenAI's Responses API and Chat
Completions, the model lists, errors (`fail 401`, `fail 429`, `fail 529`, `overload` mid-stream),
slow answers (`slow`), a web search with `pause_turn` and citations (`search`), and a long
Markdown answer (`markdown`). `cargo test` runs every API against it.

Test hooks exist only in builds with the `testhooks` feature (`scripts/build-phone.sh --release --features testhooks`, `cargo test --features testhooks`); release builds never have them. For checking screens: `ASKCTRL_TEST=1` is a separate instance (app id `com.vknxworks.AskCtrl.Test`,
its own keyring items and folders `askctrl-test`); with it, `ASKCTRL_TEST_KEY=…` gives a key kept in
memory only, `ASKCTRL_IMPORT=backup.json` applies a backup (point the API addresses at the mock),
`ASKCTRL_TAB=chats|projects|usage`, and `ASKCTRL_PAGE=a,b,…` (`ASKCTRL_PAGE_GAP` ms apart) opens
`new`, `chat/<id>`, `project/<id>`, `models`, `you`, `settings`, `providers`, `provider/<id>`,
`about-you`, `app-lock`, `search/<text>`, `demo` (synthetic chats), `send/<text>`, and on the chat
on screen `say/<text>`, `model/<provider>/<model>`, `web/on`, `attach/<path>`, `regen`,
`edit/<text>`, `prev`, `stop`.

Blur (blurbar.rs, shared by every Ctrl app) in test builds: `ASKCTRL_TEST_FRAMES=<s>[,<s>]` scrolls the biggest list under the floating bar and prints frame times; `CTRL_BLUR=0` (no blur), `CTRL_BLUR_RADIUS=<dp>`, `CTRL_BLUR_DOWNSCALE=<n>`.
With `ASKCTRL_WIDTHS=<s>` a test build prints, every <s> seconds, each widget that asks for more width than the window (or 372 px) has.

`ASKCTRL_TEST_SOAK=<s>` steps through the screens every <s> seconds for long runs (memory, threads, file descriptors; `ASKCTRL_TEST_SOAK_ONLY=a,b` for some of them) and `CTRL_TEST_RELEASE=1` reports whether each closed screen was freed (shared `src/ui/soak.rs` and `src/ui/release.rs`). `ASKCTRL_TEST_FONT=1.25` (or `CTRL_FONT_SCALE=1.25`) makes the text as large as the phone's 1.25 text size and reports what sticks out of the window.

## Releases

Releases are built by GitHub Actions, not on the PC (`.github/workflows/ci.yml`): bump `version` in
`Cargo.toml`, write the release note as the commit message's body, push to main. The tests run first;
then `scripts/make-release.sh` builds the tarball natively on aarch64 in Alpine edge, and the release is
published with the tarball, its SHA-256 and a build attestation.
