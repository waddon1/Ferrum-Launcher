//! Output sink shared by the CLI and the GUI. With no sink installed (CLI) everything prints.

use crate::modrinth::{Featured, Hit, UpdateInfo};
use crate::mods::{ModEntry, ModHit, ModProject};
use crate::module_system::minecraft_client::TheseusModpackInstance;
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};

pub enum Event {
    Log(String),
    Progress {
        label: String,
        done: usize,
        total: usize,
    },
    DeviceCode {
        uri: String,
        code: String,
    },
    Hits(Vec<Hit>),
    ModsListed {
        instance: String,
        mods: Vec<ModEntry>,
    },
    ModsEnriched {
        instance: String,
        projects: HashMap<String, ModProject>,
    },
    ModHits(Vec<ModHit>),
    PackwizHits(Vec<ModHit>),
    PackwizProgress(String),
    PackwizDone(Result<String, String>),
    PackwizInventory(Vec<crate::packwiz::StudioMod>),
    PackwizUpdates { updates: Vec<crate::packwiz::StudioModUpdate>, errors: Vec<String> },
    PackwizModUpdate { file: String, result: Result<String, String> },
    PackwizVersions { file: String, page: usize, versions: Vec<crate::packwiz::StudioModVersion>, has_more: bool, error: Option<String> },
    PackwizLoaderVersions { mc: String, loader: String, versions: Vec<String>, error: Option<String> },
    ContentHits(Vec<crate::modrinth::ContentHit>),
    ContentDone(Result<String, String>),
    /// A Mods-window action finished (search, add). Ok carries a summary line.
    ModsDone(Result<String, String>),
    /// Result of the file picker: Ok(Some(path)), Ok(None) if cancelled, Err(message) if it could not open.
    FilePicked(Result<Option<String>, String>),
    /// Result of a "Test Java" button press.
    JavaTest(String),
    /// Result of checking the saved Nexus account without changing credentials.
    NexusStatus(Result<Option<String>, String>),
    /// Result of a registered Nexus SSO authorisation.
    NexusSsoFinished(Result<String, String>),
    /// Result of disconnecting the saved Nexus account.
    NexusLogoutFinished(Result<(), String>),
    /// Result of the user-initiated LMP file-list metadata request.
    NexusModFiles(Result<Vec<serde_json::Value>, String>),
    /// A pack icon finished loading: (width, height, RGBA bytes), or None if it failed.
    Icon {
        url: String,
        image: Option<(usize, usize, Vec<u8>)>,
    },
    Featured(Vec<Featured>),
    TheseusInstances(Result<Vec<TheseusModpackInstance>, String>),
    TheseusLoginStarted(Result<serde_json::Value, String>),
    TheseusLoginFinished(Result<serde_json::Value, String>),
    TheseusAccounts(Result<serde_json::Value, String>),
    TheseusModsLoaded { instance_id: String, result: Result<Vec<crate::module_system::minecraft_client::TheseusModEntry>, String> },
    TheseusModAction { instance_id: String, result: Result<String, String> },
    TheseusModSearch { instance_id: String, result: Result<Vec<crate::mods::ModHit>, String> },
    TheseusModVersions { instance_id: String, project_id: String, result: Result<Vec<(String, String, String)>, String> },
    TheseusModPreview { instance_id: String, result: Result<(String, String, serde_json::Value), String> },
    /// (updates found, number of instances whose check failed)
    Updates(Vec<UpdateInfo>, usize),
    TaskDone(Result<String, String>),
    /// Available game and loader versions for the custom-instance dialog.
    InstanceChoices {
        versions: Vec<crate::mojang::VersionChoice>,
        loader_versions: Vec<String>,
        mc: String,
        loader: String,
        error: Option<String>,
    },
    GameExited(Result<(), String>),
    LauncherUpdateCheck(Result<Option<crate::updater::ReleaseInfo>, String>),
    LauncherUpdateReady(Result<String, String>),
    ModuleCatalogue(Result<crate::module_system::catalogue::RepositoryCatalogue, String>),
    ModuleUiAction(Result<(String, serde_json::Value), (String, String)>),
    ModuleUiActionProgress(String, String),
    ModuleUiDiscovered(Result<(crate::module_system::ui_registry::UiContributionRegistry, crate::module_system::module_client::UiDiscoveryReport), String>),
    ModuleInstalled(Result<String, String>),
    MinecraftStudioUi(Result<crate::module_system::protocol::UiContribution, String>),
    MinecraftStudioProject(Result<(crate::module_system::minecraft::StudioProjectOpenResponse, crate::module_system::minecraft::StudioProjectValidation, crate::module_system::minecraft::StudioModsListResponse), String>),
    MinecraftStudioModrinthSearch(Result<crate::module_system::minecraft::StudioModrinthSearchResponse, String>),
    MinecraftStudioCurseForgeSearch(Result<crate::module_system::minecraft::StudioCurseForgeSearchResponse, String>),
    MinecraftStudioModrinthVersions(Result<crate::module_system::minecraft::StudioModrinthVersionsResponse, String>),
    MinecraftStudioCurseForgeVersions(Result<crate::module_system::minecraft::StudioCurseForgeVersionsResponse, String>),
    MinecraftStudioModAdded(Result<String, String>),
    MinecraftStudioModrinthUpdates(Result<crate::module_system::minecraft::StudioModrinthCheckUpdatesResponse, String>),
    MinecraftStudioCurseForgeUpdates(Result<crate::module_system::minecraft::StudioCurseForgeCheckUpdatesResponse, String>),
    ModuleReleasePreview(Result<(crate::module_system::release::ModuleRelease, crate::module_system::manifest::ModuleManifest), String>),
}

static SINK: Mutex<Option<Sender<Event>>> = Mutex::new(None);
static REPAINT: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

pub fn install(tx: Sender<Event>, repaint: impl Fn() + Send + Sync + 'static) {
    *SINK.lock().unwrap() = Some(tx);
    let _ = REPAINT.set(Box::new(repaint));
}

pub fn gui_active() -> bool {
    SINK.lock().is_ok_and(|s| s.is_some())
}

pub fn emit(ev: Event) {
    if let Ok(guard) = SINK.lock()
        && let Some(tx) = guard.as_ref()
    {
        let _ = tx.send(ev);
    }
    if let Some(r) = REPAINT.get() {
        r();
    }
}

pub fn say(msg: impl Into<String>) {
    let m = msg.into();
    if gui_active() {
        emit(Event::Log(m));
    } else {
        println!("{m}");
    }
}

pub fn device_code(uri: &str, code: &str) {
    if gui_active() {
        emit(Event::DeviceCode {
            uri: uri.into(),
            code: code.into(),
        });
    } else {
        println!("\nTo sign in, open:  {uri}\nand enter the code: {code}\n");
    }
}
