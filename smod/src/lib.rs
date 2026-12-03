//! LetMeIn (LetMeIn) for Sunrise (native .smod): the hooks that feed the
//! pure-logic engine in `engine.rs`.
//!
//! The engine keeps all state behind one mutex; the hooks do the game's I/O:
//! - `client_chat_received` notes chat lines for pattern matching — overlay
//!   (action-bar) lines included, since some servers prompt there instead
//!   of chat.
//! - `client_tick_pre` polls the title/subtitle/action bar and the boss bars
//!   through `ClientSession` reads (`client_titles`, `client_boss_bars`)
//!   and notes only new or changed text, since some servers prompt there
//!   instead of chat. It also runs the delay and sends the login/register
//!   command; on join it logs in at once when a password is saved for the
//!   server and consent is recorded for it, with no prompt needed — prompts
//!   only matter when nothing is saved. The promptless login fires once per
//!   connection, a queued send is cancelled when its toggle goes off, and
//!   the toggle and the saved password are rechecked immediately before
//!   dispatch. A generated register password is saved only when the
//!   `/register` is actually sent. The one-attempt limit survives a proxy
//!   reconfiguration: it resets only on a real off-server tick, not when
//!   the server address merely changes.
//! - the consent ask is a chat line: a password saved without
//!   consent, or a register prompt with nothing saved, prints the ask
//!   once per connection; `/autologin allow` grants consent, and the
//!   saved password stays inactive until then.
//! - `register_client_commands` declares `/autologin` and `/autoregister`
//!   (with their subcommands) to the chat tree, each usage carrying an
//!   executor, so they colour and complete instead of showing red while
//!   typing. `/al` and `/lmi` are short aliases for `/autologin`, and
//!   `/autologin allow` records consent for the server the player is on.
//!   The executors are plain functions: they use the module-level state
//!   below, never borrow the registration event.
//! - `register` declares the four settings on the mod's page in Options > Mods,
//! - `client_player_logging_in` resets per connection and remembers the
//!   local player's UUID, so the profile name can be read from the tab list.
//!   It also clears the titles and boss bars seen on the previous
//!   connection. It does not reset the one-attempt limit — that survives a
//!   proxy reconfiguration and is reset only by a real off-server tick.
//!
//! The four registered settings hold the values the settings page edits.
//! Everything else the engine stores lives in the mod's own files under the
//! game's `config/` folder (`autologin-config` holds `key=value` lines for
//! the remaining config — patterns, templates, password options —,
//! `autologin-passwords` holds `server|player|password` lines, keyed by
//! server and the account's UUID — a saved password is only ever sent for
//! the exact server and account it was saved for — and
//! `autologin-consents` holds `server|player` lines, one per server the
//! player allowed auto-login and auto-register on). A saved password
//! without a consent record stays inactive until the player allows it.
//! Older name-keyed entries migrate to the UUID key on join. On first load
//! the files are migrated from the old SDK's data files
//! (`sunrise-mod-data/autologin/` in the game folder) when the new files
//! do not exist yet; a fresh install has nothing to migrate.
//! Friend-invite connections have no stable server address — the API shows
//! the display label "Friend's world" for every one — so no credential is
//! looked up or sent on them.
//!
//! Chat lines the mod prints are branded amber (#dc8d2c) and bold, in the
//! glue `answer()` helper only; the engine keeps returning plain lines.

use mod_api::text::TextStyle;
use mod_api::{
    self, ClientChatReceivedEvent, ClientHost, ClientPlayerLoggingInEvent, ClientTickPreEvent,
    Command, CommandArgument, CommandArgumentValue, CommandInvocation, Flow, Hooks, Host,
    RegisterClientCommandsEvent, Registrar, RegistrationContext, SettingChangedEvent, SettingKey,
    SettingSpec, SettingValue, Text,
};
use std::collections::BTreeMap;
use std::ops::ControlFlow;
use std::sync::{LazyLock, Mutex};

mod engine;

/// The settings the mod's page edits; the rest of the config lives in the
/// `autologin-config` file, so the commands can still change it.
const REGISTERED_SETTINGS: [&str; 4] = [
    "autodetect_login",
    "autodetect_register",
    "delay_seconds",
    "show_debug",
];

const CONFIG_FILE: &str = "autologin-config";
const PASSWORDS_FILE: &str = "autologin-passwords";
const CONSENTS_FILE: &str = "autologin-consents";
/// The old SDK's data-file names, for the one-time migration.
const OLD_CONFIG_FILE: &str = "config";
const OLD_PASSWORDS_FILE: &str = "passwords";
const OLD_CONSENTS_FILE: &str = "consents";

/// What the player is told on a Friends world: no credential activity there.
const FRIENDS_NOTICE: &str =
    "Friends worlds don't have a stable address, so auto-login is off here.";

/// The owner-bound keys `register` returned for the four settings.
#[derive(Clone, Copy)]
struct SettingKeys {
    login: SettingKey,
    register: SettingKey,
    delay: SettingKey,
    debug: SettingKey,
}

static SETTING_KEYS: LazyLock<Mutex<Option<SettingKeys>>> = LazyLock::new(|| Mutex::new(None));

/// (local player's UUID from `client_player_logging_in`, resolved profile
/// name once the tab list shows it).
static IDENTITY: LazyLock<Mutex<(Option<u128>, Option<String>)>> =
    LazyLock::new(|| Mutex::new((None, None)));

/// Last-seen (title, subtitle, action bar) text, so the per-tick title
/// read only wakes the engine when a part is new or changed. A part that
/// timed out reads back as `None` and resets its slot, so a repeat of the
/// same text counts as new.
static SEEN_TITLES: LazyLock<Mutex<(Option<String>, Option<String>, Option<String>)>> =
    LazyLock::new(|| Mutex::new((None, None, None)));

/// Boss-bar names seen on this connection, so the per-tick boss-bar read
/// only wakes the engine for a bar that is new. The read carries no bar
/// UUID, so names are the only identity; the set is replaced wholesale
/// each tick, so a bar that leaves and returns counts as new.
static SEEN_BOSS_BARS: LazyLock<Mutex<Vec<String>>> = LazyLock::new(|| Mutex::new(Vec::new()));

/// Whether the Friends-worlds notice has been shown on this connection,
/// so the tick hook says it once instead of every tick.
static FRIENDS_NOTICED: LazyLock<Mutex<bool>> = LazyLock::new(|| Mutex::new(false));

#[derive(Default)]
struct Mod;

/// One file as text, if it exists and is UTF-8. When the new file does not
/// exist yet, the old SDK's data file is read instead and copied into the
/// new location, so saved passwords, consents and config survive the SDK
/// move.
fn read_file(host: &dyn ClientHost, name: &str, old_name: &str) -> Option<String> {
    let path = host.config_dir().join(name);
    if let Ok(text) = std::fs::read_to_string(&path) {
        return Some(text);
    }
    let old_path = host
        .instance_dir()
        .join("sunrise-mod-data")
        .join(engine::ID)
        .join(old_name);
    let text = std::fs::read_to_string(old_path).ok()?;
    let _ = std::fs::write(&path, &text);
    Some(text)
}

/// Replace one file with `text`.
fn write_file(host: &dyn ClientHost, name: &str, text: &str) {
    let _ = std::fs::create_dir_all(host.config_dir());
    let _ = std::fs::write(host.config_dir().join(name), text);
}

/// `key=value` lines, one per line; the first `=` splits key from value.
fn parse_config(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            let key = key.trim();
            if key.is_empty() {
                return None;
            }
            Some((key.to_string(), value.to_string()))
        })
        .collect()
}

/// The registered setting key for a setting name, if `register` ran.
fn setting_key(name: &str) -> Option<SettingKey> {
    let keys = SETTING_KEYS.lock().unwrap_or_else(|e| e.into_inner());
    let keys = (*keys)?;
    Some(match name {
        "autodetect_login" => keys.login,
        "autodetect_register" => keys.register,
        "delay_seconds" => keys.delay,
        "show_debug" => keys.debug,
        _ => return None,
    })
}

/// Read the settings and files into the engine. The registered settings
/// come from the host's typed reads; the rest of the config and the saved
/// passwords come from the files.
fn load(host: &dyn ClientHost) {
    let config = read_file(host, CONFIG_FILE, OLD_CONFIG_FILE)
        .map(|text| parse_config(&text))
        .unwrap_or_default();
    let passwords = read_file(host, PASSWORDS_FILE, OLD_PASSWORDS_FILE);
    let consents = read_file(host, CONSENTS_FILE, OLD_CONSENTS_FILE);
    engine::load(&|key| match key {
        "autodetect_login" => setting_key(key)
            .and_then(|k| host.setting_bool(k).ok())
            .map(|b| b.to_string()),
        "autodetect_register" => setting_key(key)
            .and_then(|k| host.setting_bool(k).ok())
            .map(|b| b.to_string()),
        "show_debug" => setting_key(key)
            .and_then(|k| host.setting_bool(k).ok())
            .map(|b| b.to_string()),
        "delay_seconds" => setting_key(key)
            .and_then(|k| host.setting_f64(k).ok())
            .map(|f| format!("{}", f as u64)),
        "passwords" => passwords.clone(),
        "consents" => consents.clone(),
        _ => config.get(key).cloned(),
    });
}

/// Write the engine's queued store writes: registered settings through the
/// host, passwords and the rest of the config through files.
fn persist(host: &mut dyn ClientHost) {
    let store = engine::take_store();
    if store.is_empty() {
        return;
    }
    let mut config: BTreeMap<String, String> = read_file(host, CONFIG_FILE, OLD_CONFIG_FILE)
        .map(|text| parse_config(&text))
        .unwrap_or_default();
    let mut config_changed = false;
    for (key, value) in store {
        if key == "passwords" {
            write_file(host, PASSWORDS_FILE, &value);
        } else if key == "consents" {
            write_file(host, CONSENTS_FILE, &value);
        } else if REGISTERED_SETTINGS.contains(&key.as_str()) {
            if let Some(k) = setting_key(&key) {
                let setting = if key == "delay_seconds" {
                    value
                        .parse::<f64>()
                        .map(SettingValue::Range)
                        .unwrap_or(SettingValue::Range(1.0))
                } else {
                    SettingValue::Toggle(value == "true")
                };
                let _ = host.set_setting(k, setting);
            }
        } else {
            config.insert(key, value);
            config_changed = true;
        }
    }
    if config_changed {
        let text = config
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("\n");
        write_file(host, CONFIG_FILE, &text);
    }
}

/// A UUID as the hyphenated lowercase string the password file keys on.
fn uuid_string(uuid: u128) -> String {
    let hex = format!("{uuid:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// The joined server's address as the API shows it, if any.
/// Sunrise reports the address as `Option<&str>` (memory connections
/// have none); the `.hmod` API reported it as a plain string.
fn server_address(host: &dyn ClientHost) -> Option<String> {
    host.client_session()
        .client_server()
        .and_then(|server| server.address.map(|address| address.to_string()))
}

/// Whether `address` is the engine's display label for a friend-invite
/// connection (horizon-client `shown_address`): "Friend's world", or
/// "Friend's world (Name-****)" when the friend's nameplate shows.
/// Different Friends worlds read back as the same label, so the address
/// is not a stable destination identifier — no credential may be keyed
/// on it, until the SDK exposes a stable, non-secret one. A real
/// destination is a host:port and never contains a space, so any address
/// with a space is a display label too — the gate fails closed if the
/// label's wording ever changes.
fn friends_address(address: &str) -> bool {
    address.starts_with("Friend's world") || address.contains(' ')
}

/// The (server, player) key the engine files this connection under. The
/// player part is the local account's UUID, so a saved password can only
/// be looked up for the exact server and account it was saved for — a
/// tab-list name is only a display label, and labels can be shared
/// across connections. Until the UUID is known the profile name keys it.
/// A Friends world has no key at all: its address is the shared display
/// label above, so a credential saved for one world would be sent to
/// another.
fn current_key(host: &dyn ClientHost) -> Option<(String, String)> {
    let server = server_address(host)?;
    if friends_address(&server) {
        return None;
    }
    let uuid = {
        let id = IDENTITY.lock().unwrap_or_else(|e| e.into_inner());
        id.0
    };
    if let Some(uuid) = uuid {
        return Some((server, uuid_string(uuid)));
    }
    let player = local_player_name(host).unwrap_or_default();
    Some((server, player))
}

/// The local player's profile name, from the tab list entry with the UUID
/// `client_player_logging_in` reported; cached once found.
fn local_player_name(host: &dyn ClientHost) -> Option<String> {
    {
        let id = IDENTITY.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(name) = &id.1 {
            return Some(name.clone());
        }
        if id.0.is_none() {
            return None;
        }
    }
    let uuid = IDENTITY.lock().unwrap_or_else(|e| e.into_inner()).0?;
    let list = host.client_session().client_tab_list().ok()??;
    let mut found: Option<String> = None;
    let _ = list.visit_entries(&mut |entry| {
        if entry.uuid() == uuid {
            found = Some(entry.name().to_string());
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    if let Some(name) = found {
        let mut id = IDENTITY.lock().unwrap_or_else(|e| e.into_inner());
        id.1 = Some(name.clone());
        Some(name)
    } else {
        None
    }
}

/// Note a title part when it is new or changed; a part that timed out
/// (`None`) resets its slot, so a repeat of the same text counts as new.
fn note_new(server: &str, player: &str, current: Option<String>, slot: &mut Option<String>) {
    if let Some(text) = &current {
        if slot.as_deref() != Some(text.as_str()) {
            engine::note_chat(server, player, text);
        }
    }
    *slot = current;
}

/// Poll the on-screen title, subtitle and action bar and note only new or
/// changed text.
fn poll_titles(host: &dyn ClientHost, server: &str, player: &str) {
    let Ok(Some(titles)) = host.client_session().client_titles() else {
        return;
    };
    let current = (
        titles.title.as_ref().map(|text| host.text_string(text)),
        titles.subtitle.as_ref().map(|text| host.text_string(text)),
        titles
            .action_bar
            .as_ref()
            .map(|text| host.text_string(text)),
    );
    let mut seen = SEEN_TITLES.lock().unwrap_or_else(|e| e.into_inner());
    note_new(server, player, current.0, &mut seen.0);
    note_new(server, player, current.1, &mut seen.1);
    note_new(server, player, current.2, &mut seen.2);
}

/// Poll the boss bars and note only bars whose name was not seen.
fn poll_boss_bars(host: &dyn ClientHost, server: &str, player: &str) {
    let Ok(Some(bars)) = host.client_session().client_boss_bars() else {
        return;
    };
    let mut seen = SEEN_BOSS_BARS.lock().unwrap_or_else(|e| e.into_inner());
    let mut current: Vec<String> = Vec::with_capacity(bars.len());
    for bar in &bars {
        let text = host.text_string(&bar.name);
        if !seen.contains(&text) {
            engine::note_chat(server, player, &text);
        }
        current.push(text);
    }
    *seen = current;
}

/// Send one branded chat line: the tag in amber (#dc8d2c), bold, and the
/// message body in moon grey (#c3c6cf), two spans in one line. Built in
/// the glue `say()` helper only; the engine keeps returning plain lines.
/// `TextStyle` is `#[non_exhaustive]`, so it is built from its default
/// and the fields set, not from a struct literal.
fn say(host: &mut dyn ClientHost, line: &str) {
    let mut tag_style = TextStyle::default();
    tag_style.color = Some("#dc8d2c".to_string());
    tag_style.bold = Some(true);
    let mut body_style = TextStyle::default();
    body_style.color = Some("#c3c6cf".to_string());
    let text = Text::literal("[LetMeIn] ")
        .with_style(tag_style)
        .append(Text::literal(line).with_style(body_style));
    let _ = host.chat_line(text);
}

/// Send the engine's answer: the command (slash first) and its chat lines.
fn answer(host: &mut dyn ClientHost, send: Option<String>, lines: Vec<String>) {
    if let Some(command) = send {
        let _ = host.send_chat(&format!("/{command}"));
    }
    for line in lines {
        say(host, &line);
    }
}

/// Render one parsed argument back to the text the player typed: a
/// `String` (word/string/greedy text) arrives as typed, numbers as
/// decimal.
fn render_argument(value: &CommandArgumentValue) -> String {
    match value {
        CommandArgumentValue::String(text) => text.clone(),
        CommandArgumentValue::Integer(n) => n.to_string(),
        CommandArgumentValue::Long(n) => n.to_string(),
        CommandArgumentValue::Number(n) => {
            if n.fract() == 0.0 && n.is_finite() {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        CommandArgumentValue::Boolean(b) => b.to_string(),
        _ => String::new(),
    }
}

/// Rebuild the typed command line from a v3 invocation, WITH a leading
/// slash: the engine's `command()` strips an optional `/` and answers the
/// bare root, so the rebuilt line keeps the slash exactly as typed.
fn rebuild_command_line(literals: &[String], arguments: &[CommandArgument]) -> String {
    let mut line = format!("/{}", literals.join(" "));
    for argument in arguments {
        line.push(' ');
        line.push_str(&render_argument(&argument.value));
    }
    line
}

/// One registered usage's executor: rebuild the command line the engine
/// answers (`"/" + literals + rendered arguments`, exactly as the player
/// typed it) and run it like the old `command` hook did, including the
/// Friends-world notice substitution. Returns `Some(0)` on success;
/// `None` when the mod is off or the line is not one of the mod's commands.
fn execute_command(host: &mut dyn ClientHost, invocation: &CommandInvocation) -> Option<i32> {
    if !host.on(engine::ID) {
        return None;
    }
    let key = current_key(host);
    load(host);
    let line = rebuild_command_line(&invocation.literals, &invocation.arguments);
    let mut out = engine::command(key.as_ref().map(|(s, p)| (s.as_str(), p.as_str())), &line)?;
    // On a Friends world there is no key: the engine's "Not on a
    // server." would mislead, so say why nothing happens instead.
    if key.is_none() {
        if let Some(address) = server_address(host) {
            if friends_address(&address) {
                out.send = None;
                out.lines = vec![FRIENDS_NOTICE.to_string()];
            }
        }
    }
    answer(host, out.send, out.lines);
    persist(host);
    Some(0)
}

/// Every usage the engine answers: `/autologin` and `/autoregister`, plus
/// the `/al` and `/lmi` short aliases with the same subcommands.
const REGISTERED_USAGES: &[&str] = &[
    "autologin",
    "autologin allow",
    "autologin set <password:text>",
    "autologin status",
    "autologin help",
    "autologin toggle <which:word>",
    "autologin delay <seconds:integer>",
    "autologin pattern <which:word> <pattern:text>",
    "autoregister",
    "al",
    "al allow",
    "al set <password:text>",
    "al status",
    "al help",
    "al toggle <which:word>",
    "al delay <seconds:integer>",
    "al pattern <which:word> <pattern:text>",
    "lmi",
    "lmi allow",
    "lmi set <password:text>",
    "lmi status",
    "lmi help",
    "lmi toggle <which:word>",
    "lmi delay <seconds:integer>",
    "lmi pattern <which:word> <pattern:text>",
];

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let login = r.register_setting(SettingSpec::toggle("autodetect_login", "Auto-login", true));
        let register = r.register_setting(SettingSpec::toggle(
            "autodetect_register",
            "Auto-register",
            true,
        ));
        let delay = r.register_setting(SettingSpec::range(
            "delay_seconds",
            "Login delay",
            0.0,
            30.0,
            1.0,
            1.0,
        ));
        let debug = r.register_setting(SettingSpec::toggle("show_debug", "Debug messages", false));
        if let (Ok(login), Ok(register), Ok(delay), Ok(debug)) = (login, register, delay, debug) {
            let mut keys = SETTING_KEYS.lock().unwrap_or_else(|e| e.into_inner());
            *keys = Some(SettingKeys {
                login,
                register,
                delay,
                debug,
            });
        }
        // All four settings share one section on the mod's page.
        let _ = r.categorize_setting("autodetect_login", "LetMeIn");
        let _ = r.categorize_setting("autodetect_register", "LetMeIn");
        let _ = r.categorize_setting("delay_seconds", "LetMeIn");
        let _ = r.categorize_setting("show_debug", "LetMeIn");
    }

    fn register_client_commands(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent<'_>,
    ) {
        // The usages the engine answers, each with its executor attached,
        // so the chat box colours, completes and lists them as the game's
        // own instead of showing red. One list, so the test can prove every
        // registered usage is answered by the engine.
        for usage in REGISTERED_USAGES {
            event
                .commands
                .push(Command::new(usage).executes_client(execute_command));
        }
    }

    fn client_chat_received(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientChatReceivedEvent<'_>,
    ) -> Flow {
        if !host.on(engine::ID) {
            return Flow::Continue;
        }
        let Some((server, player)) = current_key(host) else {
            return Flow::Continue;
        };
        let text = host.text_string(&event.message);
        load(host);
        engine::note_chat(&server, &player, &text);
        persist(host);
        Flow::Continue
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        if !host.on(engine::ID) {
            return;
        }
        let key = current_key(host);
        load(host);
        if let Some((server, player)) = &key {
            poll_titles(host, server, player);
            poll_boss_bars(host, server, player);
        }
        // On a Friends world there is no key: say so once per connection,
        // instead of silently doing nothing.
        if key.is_none() {
            if let Some(address) = server_address(host) {
                if friends_address(&address) {
                    let mut noticed = FRIENDS_NOTICED.lock().unwrap_or_else(|e| e.into_inner());
                    if !*noticed {
                        *noticed = true;
                        say(host, FRIENDS_NOTICE);
                    }
                }
            }
        }
        // Migrate a password — and its consent record — saved under the
        // profile name to the account-UUID key, once the tab list has
        // shown the name. A no-op after the move (or when nothing was
        // saved that way): the key is the UUID exactly when it differs
        // from the name.
        if let Some((server, player)) = &key {
            if let Some(name) = local_player_name(host) {
                if *player != name {
                    engine::migrate_password(server, &name, player);
                    engine::migrate_consent(server, &name, player);
                }
            }
        }
        let out = engine::tick(key.as_ref().map(|(s, p)| (s.as_str(), p.as_str())));
        answer(host, out.send, out.lines);
        persist(host);
    }

    fn setting_changed(&self, _host: &dyn Host, _event: &mut SettingChangedEvent<'_>) {
        // No refresh here: load() re-reads the settings on every tick,
        // chat line and command, so the new value is picked up at once.
    }

    fn client_player_logging_in(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientPlayerLoggingInEvent,
    ) {
        {
            let mut identity = IDENTITY.lock().unwrap_or_else(|e| e.into_inner());
            *identity = (Some(event.uuid), None);
        }
        {
            let mut seen_titles = SEEN_TITLES.lock().unwrap_or_else(|e| e.into_inner());
            *seen_titles = (None, None, None);
        }
        {
            let mut seen_bars = SEEN_BOSS_BARS.lock().unwrap_or_else(|e| e.into_inner());
            seen_bars.clear();
        }
        {
            let mut noticed = FRIENDS_NOTICED.lock().unwrap_or_else(|e| e.into_inner());
            *noticed = false;
        }
        if !host.on(engine::ID) {
            return;
        }
        load(host);
        // A new connection: clear the previous session's prompts and
        // queued sends. The one-attempt limit is NOT reset here — it
        // survives a proxy reconfiguration and is reset only by a real
        // off-server tick.
        engine::new_connection();
        persist(host);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebuild_command_line_has_leading_slash() {
        assert_eq!(
            rebuild_command_line(&["autologin".to_string(), "status".to_string()], &[]),
            "/autologin status"
        );
        assert_eq!(rebuild_command_line(&["al".to_string()], &[]), "/al");
        assert_eq!(rebuild_command_line(&["lmi".to_string()], &[]), "/lmi");
    }

    #[test]
    fn lmi_alias_answers() {
        let out = engine::command(None, "/lmi status").unwrap();
        assert!(out.lines.iter().any(|l| l.contains("Server:")));
        let out = engine::command(None, "/lmi help").unwrap();
        assert!(out
            .lines
            .iter()
            .any(|l| l.contains("/lmi - short for /autologin")));
    }

    #[test]
    fn registered_usages_are_answered() {
        for usage in REGISTERED_USAGES {
            let line = usage
                .replace("<password:text>", "hunter2")
                .replace("<which:word>", "login")
                .replace("<seconds:integer>", "5")
                .replace("<pattern:text>", "please login");
            assert!(
                engine::command(None, &line).is_some(),
                "usage not answered: {usage}"
            );
        }
    }
}
