#!/usr/bin/env python3
"""Remove Modrinth app telemetry from the pinned Theseus app-lib source."""
from pathlib import Path
import json
import re
import sys

root = Path(sys.argv[1])
lib = root / "packages/app-lib"

def edit(path: str, transform):
    file = lib / path
    source = file.read_text()
    updated = transform(source)
    if updated == source:
        raise SystemExit(f"telemetry removal made no change to {path}")
    file.write_text(updated)

def replace_once(source: str, old: str, new: str, label: str) -> str:
    count = source.count(old)
    if count != 1:
        raise SystemExit(f"expected one {label}, found {count}")
    return source.replace(old, new, 1)

# Remove the analytics client and its public event/reset/drain API.
edit("Cargo.toml", lambda s: replace_once(
    s, 'modrinth-app-analytics-sdk = { workspace = true }\n', '',
    "analytics SDK dependency"))
edit("Cargo.toml", lambda s: replace_once(
    s, 'discord-rich-presence = { workspace = true }\n', '',
    "Discord Rich Presence dependency"))
edit("src/api/mod.rs", lambda s: replace_once(
    s, 'pub mod analytics;\n', '', "analytics API module declaration"))
def patch_state_mod(s: str) -> str:
    s = replace_once(s, 'pub(crate) mod app_analytics;\n\n', '',
                     "analytics state module")
    s = replace_once(s, 'mod discord;\npub use self::discord::*;\n\n', '',
                     "Discord state module")
    s, count = re.subn(
        r'    /// App analytics client,.*?\n'
        r'    pub analytics: Option<modrinth_app_analytics_sdk::AppAnalytics>,\n\n',
        '',
        s,
        count=1,
        flags=re.S,
    )
    if count != 1:
        raise SystemExit("expected one analytics state field")
    s = replace_once(s, '        let analytics = None;\n\n', '',
                     "analytics initialization")
    s = replace_once(s, '            analytics,\n', '',
                     "analytics state assignment")
    return s
edit("src/state/mod.rs", patch_state_mod)
(lib / "src/api/analytics.rs").unlink()
(lib / "src/state/app_analytics.rs").unlink()

# Remove Discord IPC implementation and keep only the friends/tunnel carrier.
def patch_presence(s: str) -> str:
    s = replace_once(
        s,
        'use super::{DiscordGuard, FriendsSocket};',
        'use super::FriendsSocket;',
        "Discord presence import",
    )
    s = replace_once(
        s,
        '    pub discord_rpc: DiscordGuard,\n',
        '',
        "Discord presence field",
    )
    s = replace_once(
        s,
        '            discord_rpc: DiscordGuard::init()?,\n',
        '',
        "Discord IPC initialization",
    )
    return s
edit("src/state/presence.rs", patch_presence)
(lib / "src/state/discord.rs").unlink()

# Settings remain in the legacy database schema for migration compatibility,
# but the runtime API can no longer re-enable telemetry or related integrations.
def patch_settings(s: str) -> str:
    s = replace_once(s, 'pub async fn set(settings: Settings) -> crate::Result<()> {',
                     'pub async fn set(mut settings: Settings) -> crate::Result<()> {',
                     "settings setter signature")
    start = s.find('pub async fn set(mut settings: Settings)')
    if start < 0:
        raise SystemExit("could not locate settings setter")
    needle = '    let state = State::get().await?;\n    let _guard = state.synced_options.lock().await;\n'
    replacement = (
        '    settings.telemetry = false;\n'
        '    settings.discord_rpc = false;\n'
        '    settings.personalized_ads = false;\n'
        + needle
    )
    prefix, suffix = s[:start], s[start:]
    suffix = replace_once(suffix, needle, replacement, "settings privacy enforcement")
    s = prefix + suffix
    start = s.find('    if !settings.telemetry {')
    if start < 0:
        raise SystemExit("could not find telemetry settings toggle block")
    end_marker = '\n\n    if shared_fullscreen_changed {'
    end = s.find(end_marker, start)
    if end < 0:
        raise SystemExit("could not find end of telemetry settings toggle block")
    return s[:start] + s[end+2:]
edit("src/api/settings.rs", patch_settings)

# Remove account sign-out analytics without changing credential operations.
def patch_mr_auth(s: str) -> str:
    s = replace_once(s, 'use crate::analytics::{self, AppEventType};\n', '',
                     "Modrinth auth analytics import")
    block = (
        '    let was_signed_in = ModrinthCredentials::get_active(&state.pool)\n'
        '        .await?\n'
        '        .is_some();\n'
        '    ModrinthCredentials::deactivate_all(&state.pool).await?;\n\n'
        '    if was_signed_in {\n'
        '        analytics::add_event(\n'
        '            "Generic",\n'
        '            AppEventType::ModrinthSignOut {\n'
        '                is_refresh_failed: false,\n'
        '            },\n'
        '        );\n'
        '    }\n'
    )
    s = replace_once(s, block,
        '    ModrinthCredentials::deactivate_all(&state.pool).await?;\n',
        "Modrinth sign-out analytics block")
    second_event = (
        '        analytics::add_event(\n'
        '            "Generic",\n'
        '            AppEventType::ModrinthSignOut {\n'
        '                is_refresh_failed: initial_session_validation_failed,\n'
        '            },\n'
        '        );\n'
    )
    s = replace_once(s, second_event, '', "account removal analytics event")
    s = replace_once(
        s,
        '    initial_session_validation_failed: bool,\n',
        '    _initial_session_validation_failed: bool,\n',
        "legacy account-removal compatibility argument",
    )
    s = replace_once(
        s,
        '/// Set `initial_session_validation_failed` when the account is removed\n'
        '/// because its stored session was invalid when the app started, so the\n'
        '/// sign-out is recorded as a failed refresh.\n',
        '/// The legacy validation flag is retained for API compatibility; no\n'
        '/// sign-out telemetry is emitted.\n',
        "obsolete account-removal telemetry documentation",
    )
    return s
edit("src/api/mr_auth.rs", patch_mr_auth)

def patch_state_mr_auth(s: str) -> str:
    s = replace_once(s, 'use crate::analytics::{self, AppEventType};\n', '',
                     "session refresh analytics import")
    block = (
        '                    analytics::add_event(\n'
        '                        "Generic",\n'
        '                        AppEventType::ModrinthSignOut {\n'
        '                            is_refresh_failed: true,\n'
        '                        },\n'
        '                    );\n\n'
    )
    return replace_once(s, block, '', "session refresh analytics event")
edit("src/state/mr_auth.rs", patch_state_mr_auth)

def patch_minecraft_auth_api(s: str) -> str:
    s = replace_once(s, 'use crate::analytics::{self, AppEventType, MicrosoftSignInFailureReason};\n', '',
                     "Minecraft auth analytics import")
    s = replace_once(s, 'use crate::state::{\n    Credentials, MinecraftAuthenticationError, MinecraftLoginFlow,\n};',
                     'use crate::state::{Credentials, MinecraftLoginFlow};',
                     "Minecraft auth analytics helper import")
    block = (
        '        analytics::add_event(\n'
        '            "Generic",\n'
        '            AppEventType::MicrosoftSignOut {\n'
        '                num_accounts_left: u32::try_from(users.len())\n'
        '                    .unwrap_or(u32::MAX),\n'
        '                was_active_account: user.active,\n'
        '            },\n'
        '        );\n\n'
    )
    s = replace_once(s, block, '', "Minecraft account sign-out analytics event")
    marker = '/// Classifies why signing in to a Microsoft account failed with `error`.\n'
    start = s.find(marker)
    if start < 0:
        raise SystemExit("could not find Minecraft sign-in analytics helper")
    return s[:start].rstrip() + '\n'
edit("src/api/minecraft_auth.rs", patch_minecraft_auth_api)

# Remove analytics-only classification helpers; preserve the authentication
# error enum and its retry/invalid-grant behaviour.
def patch_state_minecraft_auth(s: str) -> str:
    s = replace_once(
        s,
        'use modrinth_app_analytics_sdk::types::enums::{\n'
        '    MinecraftAuthErrorCode, MinecraftAuthStep as AnalyticsAuthStep,\n'
        '};\n',
        '',
        "Minecraft auth analytics types import",
    )
    s = re.sub(
        r'impl From<MinecraftAuthStep> for AnalyticsAuthStep \{.*?\n\}\n\n',
        '',
        s,
        count=1,
        flags=re.S,
    )
    s = re.sub(
        r"impl MinecraftAuthenticationError \{\n"
        r"    pub\(crate\) fn code\(&self\) -> &'static str \{.*?"
        r"    fn is_invalid_grant\(&self\) -> bool \{",
        'impl MinecraftAuthenticationError {\n    fn is_invalid_grant(&self) -> bool {',
        s,
        count=1,
        flags=re.S,
    )
    s = replace_once(
        s,
        '#[derive(Deserialize)]\nstruct XboxErrorResponse {\n    #[serde(rename = "XErr")]\n    xerr: u64,\n}\n\n',
        '',
        "Xbox analytics error payload type",
    )
    s = replace_once(s, 'use std::error::Error;\n', '', "analytics error trait import")
    s = replace_once(s, 'use std::{io, iter};\n', '', "analytics IO/iterator imports")
    if 'MinecraftAuthErrorCode' in s or 'AnalyticsAuthStep' in s or 'error_code(&self)' in s:
        raise SystemExit("Minecraft authentication analytics helpers remain")
    return s
edit("src/state/minecraft_auth.rs", patch_state_minecraft_auth)

# Remove instance creation and launch events; these do not affect install/launch.
def patch_content_set(s: str) -> str:
    s = replace_once(s, 'use crate::analytics::InstanceInfo;\n', '',
                     "content-set analytics import")
    s = replace_once(s, 'use modrinth_app_analytics_sdk::types::enums::AppLoader;\n', '',
                     "content-set analytics loader import")
    start = s.find('impl ContentSet {\n')
    if start < 0:
        raise SystemExit("could not find ContentSet impl")
    return s[:start].rstrip() + '\n'
edit("src/state/instances/model/content_set.rs", patch_content_set)

def patch_runner(s: str) -> str:
    s = replace_once(s, 'use crate::analytics::{self, AppEventType};\n', '',
                     "install runner analytics import")
    start = s.find('/// Queues an `InstanceCreated` analytics event')
    end = s.find('fn spawn_job(', start)
    if start < 0 or end < 0:
        raise SystemExit("could not locate instance-created analytics helper")
    s = s[:start] + s[end:]
    s = replace_once(s, '                track_instance_created(&request, &instance_id, state).await;\n',
                     '', "instance-created analytics invocation")
    return s
edit("src/install/runner.rs", patch_runner)

# Remove stale SQLx query metadata for the deleted analytics-ID code.
sqlx_dir = lib / ".sqlx"
if sqlx_dir.exists():
    for file in sqlx_dir.glob("*.json"):
        try:
            data = json.loads(file.read_text())
        except (ValueError, OSError):
            continue
        if "app_analytics" in data.get("query", ""):
            file.unlink()

# Fail closed if any app-lib telemetry SDK/event/reporting path remains.
manifest = (lib / "Cargo.toml").read_text()
if "modrinth-app-analytics-sdk" in manifest:
    raise SystemExit("analytics SDK dependency remains in app-lib Cargo.toml")
if "discord-rich-presence" in manifest:
    raise SystemExit("Discord IPC dependency remains in app-lib Cargo.toml")
if (lib / "src/state/discord.rs").exists():
    raise SystemExit("Discord IPC source file remains in app-lib")


checks = {
    "src": [
        "modrinth_app_analytics_sdk",
        "analytics::",
        "analytics/",
        "AppEventType",
        "MicrosoftSignInFailureReason",
        "MinecraftAuthErrorCode",
        "AnalyticsAuthStep",
        "to_analytics_instance_info",
        "track_instance_created",
        "analytics/minecraft-server-play",
        "analytics/playtime",
        "analytics/app-events",
        "pub mod analytics;",
        "app_analytics::init",
        "state.analytics",
        "DiscordGuard",
        "discord_rich_presence",
        "presence.discord_rpc",
    ],
}
for area, needles in checks.items():
    for file in (lib / area).rglob("*"):
        if not file.is_file():
            continue
        try:
            body = file.read_text()
        except (UnicodeDecodeError, OSError):
            continue
        for needle in needles:
            if needle in body:
                raise SystemExit(f"telemetry source still present ({needle}) in {file}")

print("Removed app telemetry SDK, analytics identifiers/reporting hooks, and Discord IPC. Friends socket remains available only for tunnel transport.")
