#!/usr/bin/env python3
"""Strip analytics, Discord and social presence from pinned Theseus; retain explicit tunnel transport."""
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
    s = replace_once(
        s,
        '// Ferrum does not start Discord Rich Presence or Modrinth friends sockets.',
        '// Ferrum starts tunnel transport only on explicit tunnel requests.',
        "privacy startup comment",
    )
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
        'use super::TunnelTransport;',
        "Discord presence import",
    )
    s = replace_once(s, '/// Long-running social integrations.', '/// On-demand tunnel transport state.',
                     "presence state documentation")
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

# Remove launch/exit hooks that still attempted to publish Discord activity
# and social game status. They are not required for process lifecycle.
def patch_launcher(s: str) -> str:
    call = s.find(".discord_rpc")
    while call >= 0 and s.find(".set_activity(", call, call + 160) < 0:
        call = s.find(".discord_rpc", call + 1)
    if call < 0:
        raise SystemExit("could not locate Discord launch activity call")
    start = s.rfind("let _ =", 0, call)
    end = s.find("// Create Minecraft child", call)
    if start < 0 or call - start > 600 or end < 0:
        raise SystemExit("could not bound launch presence publication hook")
    line_start = s.rfind("\\n", 0, start) + 1
    marker_line = s.rfind("\\n", 0, end) + 1
    return s[:line_start] + s[marker_line:]
edit("src/launcher/mod.rs", patch_launcher)

def patch_process(s: str) -> str:
    call = s.find(".discord_rpc")
    while call >= 0 and s.find(".clear_to_default(", call, call + 180) < 0:
        call = s.find(".discord_rpc", call + 1)
    if call < 0:
        raise SystemExit("could not locate Discord process-exit cleanup call")
    start = s.rfind("let _ =", 0, call)
    end = s.find('#[cfg(feature = "tauri")]', call)
    if start < 0 or call - start > 600 or end < 0:
        raise SystemExit("could not bound process-exit presence cleanup hook")
    line_start = s.rfind("\\n", 0, start) + 1
    return s[:line_start] + s[end:]
edit("src/state/process.rs", patch_process)

def patch_error(s: str) -> str:
    return replace_once(
        s,
        '    #[error("Discord IPC error: {0}")]\n'
        '    DiscordRichPresenceError(#[from] discord_rich_presence::error::Error),\n\n',
        '',
        "Discord IPC error conversion",
    )
edit("src/error.rs", patch_error)

# Keep the tunnel transport WebSocket only as an explicit tunnel transport.
# It must never reconnect automatically at startup or during account changes.
def patch_friends(s: str) -> str:
    start = s.find('    #[tracing::instrument(skip_all)]\n    pub async fn socket_loop(')
    end = s.find('    #[tracing::instrument(skip(self))]\n    pub async fn disconnect(', start)
    if start < 0 or end < 0:
        raise SystemExit("could not locate automatic friends socket loop")
    return s[:start] + s[end:]
edit("src/state/friends.rs", patch_friends)

# Strip all social/friend presence behaviour while retaining the tunnel wire
# protocol and local TCP bridge in FriendsSocket.
def patch_friends_tunnel_only(s: str) -> str:
    for old, new, label in [
        ('use crate::LabrinthError;\n', '', "Labrinth friend API error import"),
        ('use crate::event::FriendPayload;\n', '', "friend event payload import"),
        ('use crate::event::emit::{emit_friend, emit_notification};\n', '', "friend event emitters"),
        ('use crate::util::fetch::{FetchSemaphore, fetch_advanced, fetch_json};',
         'use crate::util::fetch::FetchSemaphore;', "friend API fetch helpers"),
        ('use anyhow::bail;\n', '', "friend API error helper"),
        ('use ariadne::ids::UserId;\n', '', "friend user ID type"),
        ('use ariadne::users::UserStatus;\n', '', "friend status type"),
        ('use chrono::{DateTime, Utc};\n', '', "social timestamps"),
        ('use reqwest::Method;\n', '', "friend API HTTP method"),
        ('use serde::{Deserialize, Serialize};\n', '', "friend API serde"),
        ('use serde_json::Value;\n', '', "notification JSON"),
        ('use bytes::Bytes;\n', '', "periodic ping payload type"),
        ('use crate::state::{ProcessManager, TunnelSocket};',
         'use crate::state::TunnelSocket;', "automatic presence process manager import"),
        ('    user_statuses: Arc<DashMap<UserId, UserStatus>>,\n', '', "friend status state"),
        ('            user_statuses: Arc::new(DashMap::new()),\n', '', "friend status initialization"),
        ('        process_manager: &ProcessManager,\n', '', "process manager tunnel argument"),
        ('                    if let Some(process) = process_manager.get_all().first() {\n'
         '                        let _ = self\n'
         '                            .update_status(Some(process.instance_name.clone()))\n'
         '                            .await;\n'
         '                    }\n\n', '', "automatic game presence publication"),
        ('                    let statuses = self.user_statuses.clone();\n', '', "friend status task state"),
        ('        self.user_statuses.clear();\n', '', "friend status disconnect cleanup"),
        ('                    tracing::info!("Connected to friends socket");',
         '                    tracing::info!("Connected to tunnel transport");',
         "tunnel connection log label"),
    ]:
        s = replace_once(s, old, new, label)

    s = replace_once(
        s,
        '        if self.is_connected().await {\n            return Ok(());\n        }\n\n',
        '        if self.is_connected().await {\n            return Ok(());\n        }\n\n        self.tunnel_sockets.clear();\n\n',
        "clear stale tunnel sockets before explicit reconnect",
    )

    # Delete the social account model and all friend/status/notification APIs.
    s = re.sub(r'\n#\[derive\(Deserialize, Serialize\)\]\npub struct UserFriend \{.*?\n\}\n', '\n', s, count=1, flags=re.S)
    start = s.find('    async fn handle_notification(')
    end = s.find('    #[tracing::instrument(skip(self))]\n    pub async fn disconnect(', start)
    if start < 0 or end < 0:
        raise SystemExit("could not locate friend notification handler")
    s = s[:start] + s[end:]

    start = s.find('    #[tracing::instrument(skip(self))]\n    pub async fn update_status(')
    end = s.find('    #[tracing::instrument(skip(self))]\n    pub async fn open_port(', start)
    if start < 0 or end < 0:
        raise SystemExit("could not locate friend/status methods")
    s = s[:start] + s[end:]

    # Incoming social messages are ignored; only tunnel messages are handled.
    start = s.find('                                            ServerToClientMessage::StatusUpdate')
    end = s.find('                                            ServerToClientMessage::SocketConnected', start)
    if start < 0 or end < 0:
        raise SystemExit("could not locate social websocket message handlers")
    s = s[:start] + s[end:]
    s = replace_once(
        s,
        '                                            ServerToClientMessage::SocketData { socket, data } => {\n'
        '                                                if let Some(mut socket) = sockets.get_mut(&socket)\n'
        '                                                    && let InternalTunnelSocket::Connected(ref stream) = *socket.value_mut().clone() {\n'
        '                                                        let _ = stream.lock().await.write_all(&data).await;\n'
        '                                                    }\n'
        '                                            },\n',
        '                                            ServerToClientMessage::SocketData { socket, data } => {\n'
        '                                                if let Some(mut socket) = sockets.get_mut(&socket)\n'
        '                                                    && let InternalTunnelSocket::Connected(ref stream) = *socket.value_mut().clone() {\n'
        '                                                        let _ = stream.lock().await.write_all(&data).await;\n'
        '                                                    }\n'
        '                                            },\n'
        '                                            _ => {},\n',
        "social message ignore fallback",
    )
    # Do not interpret non-protocol payloads as social notifications.
    s = replace_once(
        s,
        '                                                Err(_) => {\n'
        '                                                    if let Ok(notification) =\n'
        '                                                        serde_json::from_str::<Value>(&text)\n'
        '                                                    {\n'
        '                                                        let _ = Self::handle_notification(notification).await;\n'
        '                                                    }\n'
        '                                                    None\n'
        '                                                }',
        '                                                Err(_) => None',
        "text notification fallback",
    )
    s = replace_once(
        s,
        '                                                Err(_) => {\n'
        '                                                    if let Ok(notification) =\n'
        '                                                        serde_json::from_slice::<Value>(&bytes)\n'
        '                                                    {\n'
        '                                                        let _ = Self::handle_notification(notification).await;\n'
        '                                                    }\n'
        '                                                    None\n'
        '                                                }',
        '                                                Err(_) => None',
        "binary notification fallback",
    )
    return s
edit("src/state/friends.rs", patch_friends_tunnel_only)
(lib / "src/api/friends.rs").unlink()

# Rename the now tunnel-only implementation so no social/friends abstraction
# remains in Ferrum's app-lib runtime.
for source_file in (lib / "src").rglob("*.rs"):
    source = source_file.read_text()
    renamed = source.replace("FriendsSocket", "TunnelTransport").replace("friends_socket", "tunnel_transport").replace("state::friends::", "state::tunnel_transport::")
    if renamed != source:
        source_file.write_text(renamed)
state_mod_file = lib / "src/state/mod.rs"
state_mod_source = state_mod_file.read_text()
state_mod_source = replace_once(
    state_mod_source,
    'mod friends;\npub use self::friends::*;\n',
    'mod tunnel_transport;\npub use self::tunnel_transport::*;\n',
    "tunnel transport module declaration",
)
state_mod_file.write_text(state_mod_source)
(lib / "src/state/friends.rs").rename(lib / "src/state/tunnel_transport.rs")


def patch_api_mod_social(s: str) -> str:
    s = replace_once(s, 'pub mod friends;\n', '', "social friends API module")
    s = replace_once(s, '        SearchResults, SearchResultsV3, Settings, SharedInstanceAttachment,\n'
                        '        SharedInstanceRole, TeamMember, Theme, User, UserFriend, Version,\n'
                        '        WindowSize,\n'
                        '    };\n'
                        '    pub use ariadne::users::UserStatus;\n',
                     '        SearchResults, SearchResultsV3, Settings, SharedInstanceAttachment,\n'
                        '        SharedInstanceRole, TeamMember, Theme, User, Version, WindowSize,\n'
                        '    };\n',
                     "social data type exports")
    return s
edit("src/api/mod.rs", patch_api_mod_social)

# Remove the now-unused social and notification event surface.
def patch_event_mod(s: str) -> str:
    s = replace_once(
        s,
        '    Friend(FriendPayload),\n'
        '    Notification(\n'
        '        #[cfg_attr(feature = "export-ts", ts(type = "unknown"))] String,\n'
        '    ),\n',
        '',
        "social and notification event variants",
    )
    s = replace_once(
        s,
        '            FriendPayload,\n'
        '            FriendStatusPayload,\n',
        '',
        "social event TypeScript bindings",
    )
    s = re.sub(
        r'\n#\[derive\(Clone\)\]\n'
        r'#\[cfg_attr\(\n'
        r'    feature = "export-ts",\n'
        r'    derive\(ts_rs::TS, postcard_bindgen::PostcardBindings\)\n'
        r'\)\]\n'
        r'#\[serde_binhum::serde_binhum\]\n'
        r'#\[serde\(rename_all = "snake_case"\)\]\n'
        r'#\[serde\(tag = "event"\)\]\n'
        r'#\[cfg_attr\(feature = "export-ts", ts\(tag = "event", rename_all = "snake_case"\)\)\]\n'
        r'pub enum FriendPayload \{.*?'
        r'impl From<ariadne::users::UserStatus> for FriendStatusPayload \{.*?\n\}\n',
        '',
        s,
        count=1,
        flags=re.S,
    )
    if "FriendPayload" in s or "FriendStatusPayload" in s:
        raise SystemExit("friend event types remain after removal")
    return s
edit("src/event/mod.rs", patch_event_mod)

def patch_event_emit(s: str) -> str:
    s = replace_once(s, 'use super::{FriendPayload, LoadingBarId};',
                     'use super::LoadingBarId;', "friend event import")
    s = replace_once(s, 'use serde_json::Value;\n', '', "notification payload import")
    start = s.find('#[allow(unused_variables)]\npub async fn emit_friend(')
    end = s.find('// loading_join! macro', start)
    if start < 0 or end < 0:
        raise SystemExit("could not locate social event emitters")
    return s[:start] + s[end:]
edit("src/event/emit.rs", patch_event_emit)

def patch_mr_auth_tunnel(s: str) -> str:
    reconnect_call = '    reconnect_friends(&state).await?;\n\n'
    if s.count(reconnect_call) != 2:
        raise SystemExit("expected exactly two account-change tunnel reconnect calls")
    s = s.replace(
        reconnect_call,
        '    state.presence.tunnel_transport.disconnect().await?;\n\n',
    )
    start = s.find('async fn reconnect_friends(state: &crate::State)')
    end = s.find('#[tracing::instrument]\npub async fn get_credentials()', start)
    if start < 0 or end < 0:
        raise SystemExit("could not locate automatic tunnel reconnect helper")
    return s[:start] + s[end:]
edit("src/api/mr_auth.rs", patch_mr_auth_tunnel)

def patch_api_mod(s: str) -> str:
    return replace_once(s, 'pub mod tags;\n', 'pub mod tags;\npub mod tunnel;\n',
                        "explicit tunnel API module")
edit("src/api/mod.rs", patch_api_mod)

tunnel_source = '''use crate::state::TunnelSocket;

/// Opens a Modrinth tunnel to a local TCP port.
///
/// This is the only entry point that establishes the tunnel transport WebSocket.
/// The socket is created on demand and is not kept alive for social presence.
pub async fn open_port(port: u16) -> crate::Result<TunnelSocket> {
    let state = crate::State::get().await?;
    state
        .presence
        .tunnel_transport
        .connect(&state.pool, &state.api_semaphore)
        .await?;

    if !state.presence.tunnel_transport.is_connected().await {
        anyhow::bail!("Modrinth tunnel requires an authenticated account");
    }

    state.presence.tunnel_transport.open_port(port).await
}
'''
tunnel_path = lib / "src/api/tunnel.rs"
if tunnel_path.exists():
    raise SystemExit("refusing to overwrite existing tunnel API")
tunnel_path.write_text(tunnel_source)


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

# The generic launcher error classifier used the removed analytics-specific
# Minecraft error code. Keep authentication errors classifiable without
# importing or recreating analytics types.
def patch_error_classifier(s: str) -> str:
    old = '''    } else if let Some(error) =
        error.downcast_ref::<MinecraftAuthenticationError>()
    {
        error.code()
'''
    new = '''    } else if error.is::<MinecraftAuthenticationError>() {
        "minecraft_auth_error"
'''
    return replace_once(s, old, new, "Minecraft authentication error classification")
edit("src/error.rs", patch_error_classifier)

# Remove the now-unused server-project analytics lookup after its POST is gone.
def patch_instance_run(s: str) -> str:
    s = replace_once(
        s,
        '    Credentials, InstanceLink, ProcessMetadata, Settings, State,\n',
        '    Credentials, ProcessMetadata, Settings, State,\n',
        "analytics-only instance link import",
    )
    s = replace_once(s, 'use crate::util::fetch;\n', '',
                     "analytics-only server request client import")
    s = replace_once(s, 'use serde_json::json;\n', '',
                     "analytics-only JSON import")
    s = replace_once(s, 'use std::time::Duration;\n', '',
                     "analytics-only server request timeout import")
    s = replace_once(s, 'use tracing::{info, warn};\n', '',
                     "analytics-only server request logging import")
    start = s.find('    if let Some(project_id) = server_play_project_id(&context.link)')
    end = s.find('    crate::minecraft_skins::flush_pending_skin_change().await?;', start)
    if start < 0 or end < 0:
        raise SystemExit("could not locate server-play analytics handshake")
    s = s[:start] + s[end:]
    start = s.find('fn server_play_project_id(link: &InstanceLink)')
    end = s.find('pub async fn kill(instance_id: &str)', start)
    if start < 0 or end < 0:
        raise SystemExit("could not locate server-play analytics project lookup")
    return s[:start] + s[end:]
edit("src/api/instance/run.rs", patch_instance_run)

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
        "server_play_project_id",
        "analytics/minecraft-server-play",
        "analytics/playtime",
        "analytics/app-events",
        "pub mod analytics;",
        "app_analytics::init",
        "state.analytics",
        "DiscordGuard",
        "discord_rich_presence",
        "presence.discord_rpc",
        ".discord_rpc",
        "presence.tunnel_transport.update_status",
        "discord_rpc.clear_to_default",
        "FriendsSocket::socket_loop",
        "reconnect_friends(&state)",
        "reconnect_friends(",
        "FriendsSocket",
        "friends_socket",
        "mod friends;",
        "state::friends::",
        "FriendPayload",
        "FriendStatusPayload",
        "UserFriend",
        "UserStatus",
        "emit_friend",
        "emit_notification",
        "/v3/friends",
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

print("Removed app telemetry, Discord IPC, and social presence APIs. Tunnel transport connects only through the explicit tunnel API.")
