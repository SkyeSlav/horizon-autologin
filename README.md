# LetMeIn

<p align="center"><img src="logo.png" alt="LetMeIn logo: a padlock with an amber keyhole inside a white loop on a dark background" width="180"></p>

<p align="center">
  <a href="https://github.com/SkyeSlav/letmein/releases/latest"><img src="https://img.shields.io/github/v/release/SkyeSlav/letmein" alt="Latest release"></a>
  <a href="https://github.com/SkyeSlav/letmein/actions/workflows/release.yml"><img src="https://github.com/SkyeSlav/letmein/actions/workflows/release.yml/badge.svg" alt="Release build status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/SkyeSlav/letmein" alt="License: MIT"></a>
  <a href="https://github.com/SkyeSlav/letmein/commits/main"><img src="https://img.shields.io/github/last-commit/SkyeSlav/letmein" alt="Last commit"></a>
</p>

<p align="center">
  <a href="https://github.com/SkyeSlav/letmein/stargazers"><img src="https://img.shields.io/github/stars/SkyeSlav/letmein" alt="Stars"></a>
  <a href="https://github.com/SkyeSlav/letmein/releases/latest"><img src="https://img.shields.io/github/downloads/SkyeSlav/letmein/total" alt="Downloads"></a>
  <a href="https://github.com/SkyeSlav/letmein"><img src="https://img.shields.io/github/languages/top/SkyeSlav/letmein" alt="Top language"></a>
  <a href="https://github.com/starling-client/starling"><img src="https://img.shields.io/badge/Starling-Preview%207-1f1e48" alt="Built for Starling Preview 7"></a>
</p>

Auto Login & Auto Register for Starling (Rust): logs you in
on join when a password is saved for the server and you have allowed it
there, and watches for login/register prompts in chat, in title text and
in the action bar to register you when there is none.

Built for Starling. The `.smod` is a Sunrise native mod, so it also
runs on Sunrise (Starling's upstream). Originally built for Horizon; the current
build is the `.smod` below — the `.hmod` is frozen at 1.1.8, see
[Legacy (.hmod)](#legacy-hmod).

> **Releases:** grab the ready-built file from the
> [latest release](https://github.com/SkyeSlav/letmein/releases/latest)
> — no build needed. `letmein-1.2.1.smod` is the Sunrise native build
> (SDK `814d486a`, game 26.3). It loads on Starling Preview 7.

- **Auto Login on Join** — when a password is saved for the server and
  account and consent is recorded for that server, it sends `/login`
  shortly after joining, with no prompt needed, once per connection.
  Turning auto-login off cancels a login that is still
  waiting out its delay.
- **Consent, once per server** — nothing is sent automatically until
  you allow it on that server. The mod shows a notice first, naming the
  server and what it will do, and you confirm with `/autologin allow`.
  A saved password without consent stays inactive. `/autologin set`
  takes the password twice, like a register page: it is saved only when
  the two lines match. Consent is recorded per server and account, and
  after that everything is automatic.
- **Friends worlds** — a friend-invite connection has no stable address
  (the API shows the same "Friend's world" label for every one), so the
  mod sends nothing there: no auto-login, no auto-register, no saved
  passwords looked up.
- **Prompt Detection** — watches incoming chat, title text, the
  action bar and the boss bar for login/register prompts. The `.smod`
  reads titles and boss bars with the Sunrise API, so a title-only
  register prompt is caught too — the old `.hmod` could not see title
  text at all.
- **Password Storage** — saves passwords per server + player (see
  [Security](#security)). Passwords and consent saved by the earlier
  `.smod` carry over to this build; passwords saved by the `.hmod`
  do not (different folders — re-save with `/autologin set`).
- **Auto Registration** — when the server asks you to register and no
  password is saved, it first asks you to allow it on that server; once
  allowed, it generates a random password (default length 6, `a-z0-9`)
  and sends `/register <password> <password>`. The generated password
  is saved only when the `/register` is actually sent, so a cancelled
  registration leaves no credential behind.
- **Manual Commands** — `/autologin`, `/autoregister`,
  `/autologin allow`, `/autologin set <password>`. `/al` and `/lmi` are
  short aliases for `/autologin`.
- **Two-color chat** — chat lines carry an amber bold `[LetMeIn]` tag
  and a moon-grey message.
- **Configurable Patterns** — change what counts as a login/register prompt
  without rebuilding, with `/autologin pattern ...` or the settings page.

Manual triggers are the slash commands `/autologin` and `/autoregister`.

## Install

### Sunrise (`.smod`, 1.2.1)

Targets Starling; also compatible with Sunrise (Starling's upstream).

Download `letmein-1.2.1.smod` from the
[latest release](https://github.com/SkyeSlav/letmein/releases/latest),
then install it in the Sunrise launcher: Mods > Installed > Add from
source > Local `.smod` file. Or copy it into the instance's
`sunrise-native-mods/` folder and add `mod.autologin:true` to
`sunrise-mods.txt` in the same game folder. You can also install
straight from this repo (Add from source > Repository); the launcher
builds it from `smod/`.

Newly installed mods are off by default — enable it on the Mods page.
First install shows a trust notice: a native `.smod` runs unsandboxed
on your machine, so the launcher asks you to confirm it comes from a
source you trust. The install must allow native code.

Build it from this repo if you want (needs Rust 1.99+ and the
`cargo sunrise-mod` tool; the tool fetches the pinned SDK itself):

```sh
cd smod && cargo sunrise-mod build   # target/sunrise-mod/letmein-1.2.1.smod
```

## Commands

All commands are typed in chat (`/autologin ...`).

- `/autologin` — log in now with the saved password for this server.
- `/autoregister` — register now with a new generated password (saved for
  this server; the password is shown once, in your own chat only).
- `/autologin allow` — allow auto-login and auto-register on this server.
- `/autologin set <password>` — save a password for this server; type it
  twice, and it is saved only when the two lines match.
- `/autologin pattern login <text>` — what counts as a login prompt
  (default `login`).
- `/autologin pattern register <text>` — what counts as a register prompt
  (default `register`).
- `/autologin delay <seconds>` — wait before auto-login/register (0–30,
  default 1).
- `/autologin toggle login|register` — auto-detect on/off.
- `/autologin status` — this server, whether a password is saved, whether
  consent is recorded, the patterns and the delay.
- `/autologin help` — lists the commands.
- `/al` — short for `/autologin`, with the same subcommands.
- `/lmi` — short for `/autologin`, with the same subcommands.

The settings page (Options > Mods > LetMeIn) has the auto-login /
auto-register toggles, the delay (0–30s slider) and debug messages.
Patterns are free text, so they are set with the commands above.

## How it works

- On join, if a password is saved for this server and account and
  consent is recorded for that server, the mod waits the delay (default
  1s), then sends `/login <password>`. No prompt is needed, so the
  channel the server prompts on does not matter for login. Consent is
  recorded once per server by an explicit act: `/autologin allow`, a
  manual `/autologin`, or saving a password with `/autologin set`. A
  saved password without consent stays inactive, and the mod shows a
  notice once per join asking for it. The attempt is consumed once per
  connection, so it cannot repeat and trip a rate limit; turning
  auto-login off cancels a login that is still waiting out its delay,
  and the toggle and the saved password are rechecked just before
  sending. Passwords are keyed by server and account UUID: a saved
  password is only ever sent for the exact server and account it was
  saved for. One attempt per join: after sending, it stops until you
  rejoin, unless you turn that off (the disable-once-logged-in /
  disable-once-registered settings, on by default). The one-attempt
  limit survives a proxy reconfiguration: it resets only when you
  actually leave the server, not when the server address changes.
- If no password is saved, a prompt is what starts things: a chat
  line, a title or subtitle, an action-bar line, or a boss bar's name
  containing the pattern (case-insensitive). A register prompt first
  asks for consent with a notice naming the server; once allowed, it
  sends `/register <password> <password>` with a generated password,
  and saves it only when the `/register` is actually sent, so the next
  join logs in with no prompt. A login prompt with no password saved
  has nothing to send.
- Login prompts come as SystemChat from auth plugins; PlayerChat and
  DisguisedChat are watched too. The `.smod` reads them through the
  `client_chat_received` hook (chat and action bar), polls title and
  boss-bar text through the Sunrise API, and reads boss bar names —
  so all four channels are covered. If the server's prompt words
  differ, set the patterns to match them.
- Sending uses the game's own command path, so commands are signed the way
  a typed command is.

## Limitations

- **Consent is per server and account.** Nothing is sent automatically
  until you allow it on that server, once, with the notice shown first.
  A password saved by 1.1.5 or earlier has no consent record, so the
  mod asks once before using it.
- **Passwords are keyed by server and account UUID.** A saved password
  is only ever sent for the exact server and account it was saved for.
  Passwords saved under a profile name by 1.1.4 and earlier migrate to
  the UUID key on join.
- **Only lines containing the configured patterns count** (`login` /
  `register` by default, case-insensitive). If the server phrases its
  prompt differently, set the patterns to match it.
- **One attempt per join.** After sending, the mod stops until you rejoin,
  unless the disable-once-logged-in / disable-once-registered settings
  are turned off. The promptless login is consumed once per connection
  regardless, so it cannot repeat and trip a rate limit.
- **Passwords saved by the `.hmod` do not carry over.** The two
  formats keep them in different folders; re-save with
  `/autologin set <password>`. Passwords saved by the earlier `.smod`
  do carry over.

## Security

Passwords are stored **in plain text on the device**, one line per
server in `server:username:password` format. Here they live in the
mod's own config files. Anyone with access
to the device's files can read them. Do not reuse a password that matters
elsewhere; use a password made just for that server. Nothing is ever sent
anywhere except as the `/login` / `/register` commands to the server you
joined. This repo contains no passwords, and no real password should ever
be put in an issue, a log or a chat message about it.

Generated passwords come from a hand-rolled xorshift PRNG seeded from the
clock (std only, no dependencies): fine for a per-server game password,
not a cryptographic secret.

## Legacy (.hmod)

- **1.1.8 `.hmod`** (`hmod/`): the native mod for the Horizon launcher
  (0.2.70+) and the Horizon registry. Pinned to Horizon Nightly 2026-11-18
  (`0b14f8ac`, game 26.3). Frozen — no new work goes here; new work is
  the `.smod` above. It cannot see title text (the Horizon mod API has
  no title hook) and it keeps passwords in
  `horizon-mod-data/autologin/`, a different folder from the `.smod`.
- **`.hnmod` (Starling 0.8.0): discontinued after 1.1.1.** No longer
  published or tested.

## Layout

- `smod/`: the 1.2.1 native `.smod` (Rust crate on the Sunrise mod API):
  `src/engine.rs` is the shared logic with its unit tests,
  `src/lib.rs` the hooks, `sunrise-mod.toml` the manifest and pins.
- `hmod/`: the frozen 1.1.8 `.hmod` source.
- `mixins/autologin/`: the old mixin build of the same logic.
- `compatibility.json`: the Horizon and horizon-mixins pins.
- `tools/package.py`: makes the `.hnmod`.
- `horizon-registry.toml`: name, summary, description, authors and
  license for the Horizon registry entry.

## License

MIT, see [LICENSE](LICENSE).
