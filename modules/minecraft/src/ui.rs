//! Declarative screens rendered by Ferrum Core.
//!
//! Core only authorises actions declared by `action`, `modpack_card` and
//! `data_list.row_action` nodes, so per-instance commands are plain buttons
//! driven by a picker rather than `row_actions`.

use serde_json::{json, Value};

pub const NO_INSTANCE: &str = "Choose an instance";
pub const NO_MOD: &str = "Choose a mod";

pub fn describe(module_id: &str, featured_nodes: Vec<Value>, minecraft_versions: Vec<String>) -> Value {
    let latest = minecraft_versions.first().cloned().unwrap_or_default();
    let chosen = json!({"$input": "selected-instance-id"});
    let on_instance = |id: &str, label: &str, method: &str| json!({
        "type": "action", "id": id, "label": label,
        "action": {"method": method, "params": {"instance_id": chosen}}
    });
    let status = |id: &str, key: &str| json!({"type": "status", "id": id, "key": key});
    let input = |id: &str, label: &str, placeholder: &str| json!({"type": "text_input", "id": id, "label": label, "placeholder": placeholder});

    let library = json!({"id": "instances", "title": "Library", "nodes": [
        {"type": "action", "id": "refresh-instances", "label": "Refresh", "action": {"method": "minecraft.instances.list", "params": {}}},
        {"type": "dialog", "id": "create-instance-dialog", "label": "New instance", "children": [
            input("new-instance-name", "Name", "My Minecraft instance"),
            {"type": "select", "id": "new-instance-version", "label": "Minecraft version", "options": minecraft_versions, "default": latest},
            {"type": "action", "id": "create-instance-submit", "label": "Create", "action": {"method": "minecraft.instances.create", "params": {
                "name": {"$input": "new-instance-name"}, "minecraft_version": {"$input": "new-instance-version"},
                "version_id": {"$input": "new-instance-version"}, "loader": "vanilla"}}},
            status("create-instance-status", "create-instance-submit")
        ]},
        {"type": "data_list", "id": "installed-packs-list", "key": "refresh-instances", "collection": "instances",
         "primary_field": "name", "secondary_fields": [], "subtitle_field": "pack_summary",
         "badge_fields": ["minecraft_version", "loader", "loader_version"],
         "refresh_action": {"method": "minecraft.instances.list", "params": {}}},
        {"type": "group", "id": "manage-instance", "label": "Manage an instance", "children": [
            {"type": "select", "id": "selected-instance-id", "label": "Instance", "options": [NO_INSTANCE],
             "options_from": "refresh-instances", "options_field": "instance_ids"},
            on_instance("open-instance", "Show mods and resource packs", "minecraft.instances.fme.inspect"),
            on_instance("instance-apply", "Install changes", "minecraft.instances.fme.install"),
            on_instance("instance-update", "Check for updates", "minecraft.instances.fme.update"),
            status("instance-apply-status", "instance-apply"),
            status("instance-update-status", "instance-update"),
            {"type": "dialog", "id": "instance-settings-dialog", "label": "Launch settings", "children": [
                on_instance("load-instance-settings", "Show current settings", "minecraft.instances.settings.get"),
                status("instance-settings-status", "load-instance-settings"),
                {"type": "text", "id": "instance-settings-help", "text": "Leave a box blank to keep its value. Enter - to clear it."},
                input("setting-memory", "Maximum memory (MiB)", "4096"),
                input("setting-min-memory", "Minimum memory (MiB)", "1024"),
                input("setting-java", "Java path", "/usr/bin/java"),
                input("setting-jvm", "JVM arguments", ""),
                input("setting-game", "Game arguments", ""),
                {"type": "action", "id": "save-instance-settings", "label": "Save settings", "action": {"method": "minecraft.instances.settings.update", "params": {
                    "instance_id": chosen, "patch": {
                        "memory_mb": {"$input": "setting-memory"}, "min_memory_mb": {"$input": "setting-min-memory"},
                        "java_path": {"$input": "setting-java"}, "jvm_args": {"$input": "setting-jvm"}, "game_args": {"$input": "setting-game"}}}}},
                status("save-instance-settings-status", "save-instance-settings")
            ]},
            {"type": "dialog", "id": "rename-dialog", "label": "Rename or duplicate", "children": [
                input("instance-new-name", "New name", ""),
                {"type": "action", "id": "instance-rename", "label": "Rename", "action": {"method": "minecraft.instances.rename", "params": {"instance_id": chosen, "new_name": {"$input": "instance-new-name"}}}},
                {"type": "action", "id": "instance-duplicate", "label": "Duplicate", "action": {"method": "minecraft.instances.duplicate", "params": {"instance_id": chosen, "new_name": {"$input": "instance-new-name"}}}},
                status("instance-rename-status", "instance-rename"),
                status("instance-duplicate-status", "instance-duplicate")
            ]},
            {"type": "dialog", "id": "delete-dialog", "label": "Delete…", "children": [
                {"type": "text", "id": "delete-warning", "text": "This permanently deletes the selected instance, including its worlds."},
                on_instance("instance-delete", "Delete permanently", "minecraft.instances.remove"),
                status("instance-delete-status", "instance-delete")
            ]}
        ]},
        {"type": "group", "id": "instance-contents", "label": "Mods", "children": [
            {"type": "data_list", "id": "instance-mod-inventory", "key": "open-instance", "collection": "mods",
             "primary_field": "name", "secondary_fields": ["provider", "side", "enabled", "pinned"],
             "refresh_action": {"method": "minecraft.instances.fme.inspect", "params": {"instance_id": chosen}},
             "row_action_label": "Enable / disable",
             "row_action": {"method": "minecraft.instances.fme.mods.set_enabled", "params": {"instance_id": {"$item": "instance_id"}, "provider": {"$item": "provider"}, "project_id": {"$item": "project_id"}}}},
            {"type": "select", "id": "remove-mod-choice", "label": "Remove", "options": [NO_MOD], "options_from": "open-instance", "options_field": "dependency_options"},
            {"type": "action", "id": "remove-mod", "label": "Remove mod", "action": {"method": "minecraft.instances.fme.mods.remove", "params": {"instance_id": chosen, "dependency": {"$input": "remove-mod-choice"}}}},
            status("remove-mod-status", "remove-mod")
        ]},
        {"type": "group", "id": "instance-resource-packs", "label": "Resource packs", "children": [
            {"type": "data_list", "id": "resource-packs-inventory", "key": "open-instance", "collection": "resource_packs",
             "primary_field": "name", "secondary_fields": ["provider", "enabled", "installed"]}
        ]},
        {"type": "group", "id": "instance-add-mods", "label": "Add mods from Modrinth", "children": [
            input("instance-mod-query", "Search", "Sodium, JEI, Create…"),
            {"type": "action", "id": "instance-mod-search", "label": "Search", "action": {"method": "minecraft.instances.fme.provider.search", "params": {"instance_id": chosen, "provider": "modrinth", "query": {"$input": "instance-mod-query"}, "limit": 30}}},
            {"type": "data_list", "id": "instance-mod-results", "key": "instance-mod-search", "collection": "results",
             "primary_field": "name", "secondary_fields": ["summary", "downloads"], "row_action_label": "Choose version",
             "row_action": {"method": "minecraft.instances.fme.provider.versions", "params": {"instance_id": chosen, "provider": "modrinth", "project_id": {"$item": "project_id"}, "limit": 50}}},
            {"type": "data_list", "id": "instance-mod-version-results", "key": "instance-mod-results", "collection": "versions",
             "primary_field": "name", "secondary_fields": ["version_number", "version_type", "date_published"], "row_action_label": "Add mod",
             "row_action": {"method": "minecraft.instances.fme.mods.add", "params": {"instance_id": chosen, "provider": "modrinth", "project_id": {"$item": "project_id"}, "version_id": {"$item": "version_id"}, "path": {"$item": "install_path"}, "side": "both", "required": true}}}
        ]}
    ]});

    let browse = json!({"id": "browse", "title": "Browse modpacks", "nodes": [
        {"type": "group", "id": "browse-modrinth", "label": "Modrinth", "children": [
            input("modrinth-query", "Search", "Cobblemon, performance, tech…"),
            {"type": "action", "id": "browse-modrinth-search", "label": "Search Modrinth", "action": {"method": "minecraft.modpacks.search_modrinth", "params": {"query": {"$input": "modrinth-query"}}}},
            {"type": "data_list", "id": "browse-modrinth-results", "key": "browse-modrinth-search", "collection": "results",
             "primary_field": "title", "subtitle_field": "description", "secondary_fields": ["downloads", "project_url"], "row_action_label": "Install",
             "row_action": {"method": "minecraft.modpacks.install_modrinth", "params": {"project_slug": {"$item": "slug"}, "instance_name": {"$item": "title"}}}}
        ]},
        {"type": "group", "id": "browse-curseforge", "label": "CurseForge", "children": [
            {"type": "text", "id": "browse-curseforge-help", "text": "Needs an API key, which you can add under Settings."},
            input("curseforge-query", "Search", "Modpack name"),
            {"type": "action", "id": "browse-curseforge-search", "label": "Search CurseForge", "action": {"method": "minecraft.modpacks.search_curseforge", "params": {"query": {"$input": "curseforge-query"}}}},
            {"type": "data_list", "id": "browse-curseforge-results", "key": "browse-curseforge-search", "collection": "results",
             "primary_field": "title", "subtitle_field": "description", "secondary_fields": ["downloads", "project_url"],
             "versions_field": "versions", "default_version_field": "default_version", "row_action_label": "Install",
             "row_action": {"method": "minecraft.modpacks.install_curseforge", "params": {"project_id": {"$item": "project_id"}, "file_id": {"$selected_version": true}, "instance_name": {"$item": "title"}}}}
        ]}
    ]});

    let mut screens = vec![json!({"id": "featured", "title": "Featured", "nodes": featured_nodes}), browse, library];
    let Value::Array(studio_and_settings) = json!([
                        {
                            "id": "modpack-project",
                            "title": "Studio: Project",
                            "nodes": [
                                { "type": "text", "id": "studio-project-intro", "text": "Create or open a native Ferrum Modpack Engine project. The selected project folder is shared with the other Studio screens, so choose it here once." },
                                { "type": "group", "id": "studio-fme-project-group", "label": "Project setup", "children": [
                                    { "type": "text", "id": "studio-fme-project-note", "text": "FME manifests and lockfiles are the source of truth. Creating or editing a manifest does not automatically change installed files; use the explicit resolve and install action on the Mods screen." },
                                    { "type": "folder_picker", "id": "studio-fme-project-path", "label": "Active FME project folder", "placeholder": "Choose a new or existing FME project folder…" },
                                    { "type": "text_input", "id": "studio-fme-project-name", "label": "Modpack name", "placeholder": "My Modpack" },
                                    { "type": "text_input", "id": "studio-fme-project-author", "label": "Author", "placeholder": "Author name" },
                                    { "type": "text_input", "id": "studio-fme-project-minecraft", "label": "Minecraft version", "placeholder": "1.21.11" },
                                    { "type": "select", "id": "studio-fme-project-loader", "label": "Mod loader", "options": ["neoforge", "fabric", "forge", "quilt", "vanilla"], "default": "neoforge" },
                                    { "type": "text_input", "id": "studio-fme-project-loader-version", "label": "Exact loader version", "placeholder": "Required for modded projects" },
                                    { "type": "action", "id": "studio-fme-create-project", "label": "Create native FME project", "action": { "method": "fme.project.create", "params": { "project_path": { "$input": "studio-fme-project-path" }, "name": { "$input": "studio-fme-project-name" }, "author": { "$input": "studio-fme-project-author" }, "minecraft_version": { "$input": "studio-fme-project-minecraft" }, "loader": { "$input": "studio-fme-project-loader" }, "loader_version": { "$input": "studio-fme-project-loader-version" } } } },
                                    { "type": "status", "id": "studio-fme-create-status", "key": "studio-fme-create-project" },
                                    { "type": "action", "id": "studio-fme-inspect-project", "label": "Open / inspect selected project", "action": { "method": "fme.project.inspect", "params": { "project_path": { "$input": "studio-fme-project-path" } } } },
                                    { "type": "status", "id": "studio-fme-inspect-status", "key": "studio-fme-inspect-project" },
                                    { "type": "data_list", "id": "studio-fme-resource-packs", "key": "studio-fme-inspect-project", "collection": "resource_packs", "primary_field": "name", "secondary_fields": ["path", "provider", "managed", "installed"] }
                                ] }
                            ]
                        },
                        {
                            "id": "modpack-mods",
                            "title": "Studio: Mods",
                            "nodes": [
                                { "type": "text", "id": "studio-mods-intro", "text": "Manage dependencies in the active FME project. Choose the project folder on the Project screen; it remains available as you move between Studio screens." },
                                { "type": "group", "id": "studio-fme-inventory-group", "label": "Project mod inventory", "children": [
                                    { "type": "text", "id": "studio-fme-inventory-note", "text": "Removing a dependency removes it from the manifest but leaves its existing file on disk. Refresh the inventory after making changes." },
                                    { "type": "action", "id": "studio-fme-refresh-inventory", "label": "Refresh inventory", "action": { "method": "fme.project.inspect", "params": { "project_path": { "$input": "studio-fme-project-path" } } } },
                                    { "type": "data_list", "id": "studio-fme-mod-inventory", "key": "studio-fme-refresh-inventory", "collection": "mods", "primary_field": "name", "secondary_fields": ["provider", "version_id", "path", "side", "required", "pinned"], "row_action_label": "Remove", "row_action": { "method": "fme.mods.remove", "params": { "project_path": { "$input": "studio-fme-project-path" }, "provider": { "$item": "provider" }, "project_id": { "$item": "project_id" } } }, "refresh_action": { "method": "fme.project.inspect", "params": { "project_path": { "$input": "studio-fme-project-path" } } } }
                                ] },
                                { "type": "group", "id": "studio-fme-discovery-group", "label": "Discover and add mods", "children": [
                                    { "type": "text", "id": "studio-fme-add-heading", "text": "Search compatible projects, then load available versions. CurseForge search requires an API key configured in Minecraft Settings." },
                                    { "type": "select", "id": "studio-fme-add-provider", "label": "Provider", "options": ["modrinth", "curseforge"], "default": "modrinth" },
                                    { "type": "text_input", "id": "studio-fme-provider-query", "label": "Search mods", "placeholder": "e.g. Sodium, JEI, Create" },
                                    { "type": "action", "id": "studio-fme-provider-search", "label": "Search compatible mods", "action": { "method": "fme.provider.search", "params": { "project_path": { "$input": "studio-fme-project-path" }, "provider": { "$input": "studio-fme-add-provider" }, "query": { "$input": "studio-fme-provider-query" }, "limit": 30 } } },
                                    { "type": "status", "id": "studio-fme-provider-search-status", "key": "studio-fme-provider-search" },
                                    { "type": "data_list", "id": "studio-fme-provider-results", "key": "studio-fme-provider-search", "collection": "results", "primary_field": "name", "secondary_fields": ["provider", "project_id", "downloads", "summary"], "row_action_label": "Show compatible versions", "row_action": { "method": "fme.provider.versions", "params": { "project_path": { "$input": "studio-fme-project-path" }, "provider": { "$item": "provider" }, "project_id": { "$item": "project_id" }, "limit": 50 } } },
                                    { "type": "data_list", "id": "studio-fme-provider-version-results", "key": "studio-fme-provider-results", "collection": "versions", "primary_field": "name", "secondary_fields": ["version_number", "version_type", "date_published", "install_path"], "row_action_label": "Add to project", "row_action": { "method": "fme.mods.add", "params": { "project_path": { "$input": "studio-fme-project-path" }, "provider": { "$item": "provider" }, "project_id": { "$item": "project_id" }, "version_id": { "$item": "version_id" }, "path": { "$item": "install_path" }, "side": "both", "required": true } } }
                                ] },
                                { "type": "group", "id": "studio-fme-policy-group", "label": "Dependency policies", "children": [
                                    { "type": "text", "id": "studio-fme-manage-heading", "text": "Choose a dependency from the active project inventory, then update its policy." },
                                    { "type": "select", "id": "studio-fme-manage-dependency", "label": "Dependency", "options": ["select-dependency"], "default": "select-dependency", "options_from": "studio-fme-refresh-inventory", "options_field": "dependency_options" },
                                    { "type": "action", "id": "studio-fme-pin-mod", "label": "Pin dependency", "action": { "method": "fme.mods.set_policy", "params": { "project_path": { "$input": "studio-fme-project-path" }, "dependency": { "$input": "studio-fme-manage-dependency" }, "pinned": true } } },
                                    { "type": "action", "id": "studio-fme-unpin-mod", "label": "Unpin dependency", "action": { "method": "fme.mods.set_policy", "params": { "project_path": { "$input": "studio-fme-project-path" }, "dependency": { "$input": "studio-fme-manage-dependency" }, "pinned": false } } },
                                    { "type": "action", "id": "studio-fme-mark-optional", "label": "Mark optional", "action": { "method": "fme.mods.set_policy", "params": { "project_path": { "$input": "studio-fme-project-path" }, "dependency": { "$input": "studio-fme-manage-dependency" }, "required": false } } },
                                    { "type": "action", "id": "studio-fme-mark-required", "label": "Mark required", "action": { "method": "fme.mods.set_policy", "params": { "project_path": { "$input": "studio-fme-project-path" }, "dependency": { "$input": "studio-fme-manage-dependency" }, "required": true } } }
                                ] },
                                { "type": "group", "id": "studio-fme-install-group", "label": "Resolve and install", "children": [
                                    { "type": "text", "id": "studio-fme-install-note", "text": "This resolves the dependencies declared by the manifest and installs verified files. Manifest edits do not reconcile existing files until this action is run." },
                                    { "type": "action", "id": "studio-fme-install-project", "label": "Resolve and install FME project", "action": { "method": "fme.install.project", "params": { "project_path": { "$input": "studio-fme-project-path" } } } },
                                    { "type": "status", "id": "studio-fme-install-project-status", "key": "studio-fme-install-project" }
                                ] }
                            ]
                        },
                        {
                            "id": "modpack-import-export",
                            "title": "Studio: Import & export",
                            "nodes": [
                                { "type": "text", "id": "studio-transfer-intro", "text": "Convert supported modpack formats into native FME projects, or export verified FME projects for distribution. Select the destination project on the Project screen first." },
                                { "type": "group", "id": "studio-fme-import-group", "label": "Import into FME", "children": [
                                    { "type": "text", "id": "studio-fme-import-note", "text": "Packwiz folder and ZIP imports convert supported Modrinth and CurseForge metafiles and copy indexed overrides. Modrinth .mrpack and CurseForge ZIP archives are also supported. Unsupported custom Packwiz sources are reported." },
                                    { "type": "folder_picker", "id": "studio-fme-packwiz-folder", "label": "Packwiz project folder", "placeholder": "Choose a folder containing pack.toml…" },
                                    { "type": "action", "id": "studio-fme-import-packwiz-folder", "label": "Import Packwiz folder", "action": { "method": "fme.import.packwiz", "params": { "source_path": { "$input": "studio-fme-packwiz-folder" }, "project_path": { "$input": "studio-fme-project-path" } } } },
                                    { "type": "status", "id": "studio-fme-import-packwiz-folder-status", "key": "studio-fme-import-packwiz-folder" },
                                    { "type": "text_input", "id": "studio-fme-packwiz-zip", "label": "Packwiz ZIP archive path", "placeholder": "/path/to/packwiz-project.zip" },
                                    { "type": "action", "id": "studio-fme-import-packwiz-zip", "label": "Import Packwiz ZIP", "action": { "method": "fme.import.packwiz", "params": { "source_path": { "$input": "studio-fme-packwiz-zip" }, "project_path": { "$input": "studio-fme-project-path" } } } },
                                    { "type": "status", "id": "studio-fme-import-packwiz-zip-status", "key": "studio-fme-import-packwiz-zip" },
                                    { "type": "text_input", "id": "studio-fme-import-archive", "label": "Modpack archive path", "placeholder": "/path/to/modpack.mrpack or .zip" },
                                    { "type": "action", "id": "studio-fme-import-mrpack", "label": "Import Modrinth MRPack", "action": { "method": "fme.import.mrpack", "params": { "archive_path": { "$input": "studio-fme-import-archive" }, "project_path": { "$input": "studio-fme-project-path" } } } },
                                    { "type": "status", "id": "studio-fme-import-mrpack-status", "key": "studio-fme-import-mrpack" },
                                    { "type": "action", "id": "studio-fme-import-curseforge", "label": "Import CurseForge ZIP", "action": { "method": "fme.import.curseforge", "params": { "archive_path": { "$input": "studio-fme-import-archive" }, "project_path": { "$input": "studio-fme-project-path" } } } },
                                    { "type": "status", "id": "studio-fme-import-curseforge-status", "key": "studio-fme-import-curseforge" }
                                ] },
                                { "type": "group", "id": "studio-fme-export-group", "label": "Export from FME", "children": [
                                    { "type": "text", "id": "studio-fme-export-note", "text": "Exports are generated from the validated FME manifest and lockfile. Managed files must be installed and verified first. CurseForge export requires CurseForge IDs for every mod and cannot represent client/server-only entries. Packwiz export is not yet implemented." },
                                    { "type": "text_input", "id": "studio-fme-export-destination", "label": "Archive destination", "placeholder": "/path/to/modpack.mrpack or .zip" },
                                    { "type": "action", "id": "studio-fme-export-mrpack", "label": "Export Modrinth MRPack", "action": { "method": "fme.export.mrpack", "params": { "project_path": { "$input": "studio-fme-project-path" }, "destination_path": { "$input": "studio-fme-export-destination" } } } },
                                    { "type": "status", "id": "studio-fme-export-mrpack-status", "key": "studio-fme-export-mrpack" },
                                    { "type": "action", "id": "studio-fme-export-curseforge", "label": "Export CurseForge ZIP", "action": { "method": "fme.export.curseforge", "params": { "project_path": { "$input": "studio-fme-project-path" }, "destination_path": { "$input": "studio-fme-export-destination" } } } },
                                    { "type": "status", "id": "studio-fme-export-curseforge-status", "key": "studio-fme-export-curseforge" }
                                ] },
                                { "type": "group", "id": "studio-fme-server-group", "label": "Native server deployment", "children": [
                                    { "type": "text", "id": "studio-fme-server-note", "text": "Deploy a dedicated NeoForge server from the active FME project. Client-only dependencies are excluded; review eula.txt before starting the server." },
                                    { "type": "text_input", "id": "studio-fme-server-destination", "label": "New server directory", "placeholder": "Choose a new directory outside the project…" },
                                    { "type": "action", "id": "studio-fme-server-install", "label": "Deploy native FME NeoForge server", "action": { "method": "fme.server.install", "params": { "project_path": { "$input": "studio-fme-project-path" }, "destination_path": { "$input": "studio-fme-server-destination" } } } },
                                    { "type": "status", "id": "studio-fme-server-install-status", "key": "studio-fme-server-install" }
                                ] }
                            ]
                        },
                        {
                            "id": "settings",
                            "title": "Settings",
                            "nodes": [
                                { "type": "text", "id": "minecraft-settings-intro", "text": "Minecraft-specific account and service settings are managed by this module. Credentials are stored in your operating system's secure credential store." },
                                { "type": "text", "id": "preferences-heading", "text": "Game preferences" },
                                { "type": "text", "id": "instance-directory-heading", "text": "Instance installation location" },
                                { "type": "text", "id": "instance-directory-help", "text": "Choose where new Minecraft instances and modpacks are installed. Existing instances are not moved when this location changes. The default is the Minecraft module data folder." },
                                { "type": "folder_picker", "id": "minecraft-instance-directory", "label": "Instance installation directory", "placeholder": "Choose a folder for Minecraft instances…" },
                                { "type": "action", "id": "load-minecraft-preferences", "label": "Load current preferences", "action": { "method": "minecraft.settings.preferences.get", "params": {} } },
                                { "type": "text_input", "id": "default-memory-gb", "label": "Default memory (GB)", "placeholder": "Blank keeps current" },
                                { "type": "select", "id": "offline-mode", "label": "Offline mode", "options": ["keep current", "false", "true"], "default": "keep current" },
                                { "type": "text_input", "id": "offline-player-name", "label": "Offline player name", "placeholder": "Blank keeps current" },
                                { "type": "select", "id": "sandbox-mode", "label": "Sandbox game process", "options": ["keep current", "false", "true"], "default": "keep current" },
                                { "type": "action", "id": "save-minecraft-preferences", "label": "Save Minecraft preferences", "action": { "method": "minecraft.settings.preferences.update", "params": { "memory_gb": { "$input": "default-memory-gb" }, "offline": { "$input": "offline-mode" }, "offline_name": { "$input": "offline-player-name" }, "sandbox": { "$input": "sandbox-mode" }, "instance_directory": { "$input": "minecraft-instance-directory" } } } },
                                { "type": "status", "id": "preferences-loaded", "key": "load-minecraft-preferences" },
                                { "type": "status", "id": "preferences-saved", "key": "save-minecraft-preferences" },
                                { "type": "text", "id": "curseforge-settings-heading", "text": "CurseForge API access" },
                                { "type": "text_input", "id": "curseforge-api-key", "label": "CurseForge API key", "placeholder": "Paste your CurseForge API key", "secret": true },
                                { "type": "action", "id": "curseforge-save-key", "label": "Save API key securely", "action": { "method": "minecraft.settings.curseforge.save", "params": { "api_key": { "$input": "curseforge-api-key" } } } },
                                { "type": "action", "id": "curseforge-remove-key", "label": "Remove saved API key", "action": { "method": "minecraft.settings.curseforge.remove", "params": {} } },
                                { "type": "status", "id": "curseforge-save-result", "key": "curseforge-save-key" },
                                { "type": "status", "id": "curseforge-remove-result", "key": "curseforge-remove-key" },
                                { "type": "text", "id": "minecraft-settings-note", "text": "Microsoft sign-in, skin uploads, cape management and the rotating 3D skin preview are available under Account & Skins." }
                            ]
                        },
                        {
                            "id": "account",
                            "title": "Account & Skins",
                            "nodes": [
                                { "type": "text", "id": "account-intro", "text": "Connect your Microsoft account to manage your Minecraft: Java Edition profile and skin." },
                                { "type": "action", "id": "account-status", "label": "Refresh account status", "action": { "method": "minecraft.account.status", "params": {} } },
                                { "type": "dialog", "id": "microsoft-sign-in-dialog", "label": "Sign in with Microsoft", "children": [
                                    { "type": "text", "id": "microsoft-sign-in-intro", "text": "Scan the QR code to open Microsoft's verification page with your code included. Your code is also shown below if you need to enter it manually. Keep Ferrum open; sign-in will finish automatically after approval." },
                                    { "type": "action", "id": "microsoft-sign-in", "label": "Start Microsoft sign-in", "action": { "method": "minecraft.account.begin_login", "params": {} } },
                                    { "type": "status", "id": "account-sign-in-result", "key": "microsoft-sign-in" },
                                    { "type": "action", "id": "microsoft-sign-in-complete", "label": "Complete Microsoft sign-in", "action": { "method": "minecraft.account.complete_login", "params": {} } },
                                    { "type": "status", "id": "account-complete-result", "key": "microsoft-sign-in-complete" }
                                ] },
                                { "type": "action", "id": "microsoft-sign-out", "label": "Sign out", "action": { "method": "minecraft.account.logout", "params": {} } },
                                { "type": "status", "id": "account-status-result", "key": "account-status" },
                                { "type": "status", "id": "account-sign-out-result", "key": "microsoft-sign-out" },
                                { "type": "group", "id": "skin-preview-section", "label": "Current appearance", "children": [
                                    { "type": "action", "id": "skin-preview-assets", "label": "Refresh skin preview", "action": { "method": "minecraft.skin.preview_assets", "params": {} } },
                                    { "type": "avatar_preview", "id": "rotating-player-preview", "key": "skin-preview-assets" },
                                    { "type": "status", "id": "skin-upload-result", "key": "skin-upload" },
                                    { "type": "status", "id": "skin-reset-result", "key": "skin-reset" }
                                ] },
                                { "type": "group", "id": "skin-library-section", "label": "Skin library", "children": [
                                    { "type": "text", "id": "skin-library-help", "text": "Import skins by image URL or Minecraft username, then select a preview to upload it." },
                                    { "type": "text_input", "id": "skin-library-url", "label": "Skin image URL", "placeholder": "https://example.com/skin.png" },
                                    { "type": "text_input", "id": "skin-library-url-name", "label": "Name for imported skin", "placeholder": "My skin" },
                                    { "type": "action", "id": "skin-library-import-url", "label": "Import skin from URL", "action": { "method": "minecraft.skin.library.import_url", "params": { "url": { "$input": "skin-library-url" }, "name": { "$input": "skin-library-url-name" } } } },
                                    { "type": "text_input", "id": "skin-library-username", "label": "Minecraft username", "placeholder": "Player name" },
                                    { "type": "action", "id": "skin-library-import-username", "label": "Import skin by username", "action": { "method": "minecraft.skin.library.import_username", "params": { "username": { "$input": "skin-library-username" } } } },
                                    { "type": "action", "id": "skin-library-list", "label": "Refresh skin library", "action": { "method": "minecraft.skin.library.list", "params": {} } },
                                    { "type": "data_list", "id": "skin-library-items", "key": "skin-library-list", "collection": "skins", "primary_field": "name", "secondary_fields": [], "image_field": "preview_png_base64", "refresh_action": { "method": "minecraft.skin.library.list", "params": {} }, "row_action_label": "Use this skin", "row_action": { "method": "minecraft.skin.upload", "params": { "path": { "$item": "path" }, "model": "CLASSIC" } } },
                                    { "type": "status", "id": "skin-library-url-result", "key": "skin-library-import-url" },
                                    { "type": "status", "id": "skin-library-username-result", "key": "skin-library-import-username" }
                                ] },
                                { "type": "group", "id": "skin-upload-section", "label": "Upload a skin file", "children": [
                                    { "type": "text_input", "id": "skin-file-path", "label": "PNG skin file path", "placeholder": "/path/to/skin.png" },
                                    { "type": "select", "id": "skin-model", "label": "Player model", "options": ["CLASSIC", "SLIM"], "default": "CLASSIC" },
                                    { "type": "action", "id": "skin-upload", "label": "Upload skin", "action": { "method": "minecraft.skin.upload", "params": { "path": { "$input": "skin-file-path" }, "model": { "$input": "skin-model" } } } },
                                    { "type": "action", "id": "skin-reset", "label": "Reset active skin", "action": { "method": "minecraft.skin.reset", "params": {} } }
                                ] },
                                { "type": "group", "id": "cape-wardrobe-section", "label": "Cape wardrobe", "children": [
                                    { "type": "text", "id": "cape-instructions", "text": "Your available capes appear below with previews. Select Equip on the cape you want to wear." },
                                    { "type": "action", "id": "cape-profile", "label": "Refresh available capes", "action": { "method": "minecraft.skin.profile", "params": {} } },
                                    { "type": "data_list", "id": "cape-list", "key": "cape-profile", "collection": "capes", "primary_field": "alias", "secondary_fields": ["state"], "image_field": "preview_png_base64", "refresh_action": { "method": "minecraft.skin.profile", "params": {} }, "row_action_label": "Equip cape", "row_action": { "method": "minecraft.skin.set_cape", "params": { "cape_id": { "$item": "id" } } } },
                                    { "type": "action", "id": "cape-remove", "label": "Remove active cape", "action": { "method": "minecraft.skin.remove_cape", "params": {} } },
                                    { "type": "status", "id": "cape-remove-result", "key": "cape-remove" }
                                ] }
                            ]
                        }
    ]) else { unreachable!("array literal") };
    screens.extend(studio_and_settings);
    json!({"schema_version": 1, "module_id": module_id, "screens": screens})
}

/// Lists to reload after a method changes what they show.
pub fn refreshed_by(method: &str) -> Option<&'static str> {
    match method {
        "minecraft.instances.create" | "minecraft.instances.duplicate" | "minecraft.instances.remove"
        | "minecraft.instances.rename" | "minecraft.modpacks.install_modrinth"
        | "minecraft.modpacks.install_curseforge" => Some("refresh-instances"),
        "minecraft.instances.fme.mods.add" | "minecraft.instances.fme.mods.remove"
        | "minecraft.instances.fme.mods.set_enabled" | "minecraft.instances.fme.update" => Some("open-instance"),
        "fme.mods.add" | "fme.mods.remove" | "fme.mods.set_policy" => Some("studio-fme-refresh-inventory"),
        "minecraft.skin.library.import_url" | "minecraft.skin.library.import_username" => Some("skin-library-list"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn walk<'a>(value: &'a Value, out: &mut Vec<&'a Value>) {
        match value {
            Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
            Value::Object(object) => { out.push(value); object.values().for_each(|item| walk(item, out)); }
            _ => {}
        }
    }

    #[test]
    fn every_action_is_permitted_and_dispatchable_by_core() {
        let ui = describe("test", Vec::new(), vec!["1.21.11".into()]);
        let manifest: Value = serde_json::from_str(include_str!("../module.json")).unwrap();
        let permitted: HashSet<&str> = manifest["rpc_permissions"].as_array().unwrap().iter().filter_map(|rule| rule["method"].as_str()).collect();
        let mut nodes = Vec::new();
        walk(&ui, &mut nodes);
        let mut ids = HashSet::new();
        for node in &nodes {
            if let Some(id) = node.get("id").and_then(Value::as_str) { assert!(ids.insert(id), "duplicate id {id}"); }
            if let Some(method) = node.get("method").and_then(Value::as_str) { assert!(permitted.contains(method), "{method} is not in module.json"); }
            assert!(node.get("row_actions").is_none(), "Core rejects row_actions");
            if let Some(refresh) = node.get("refresh_action") {
                assert!(nodes.iter().any(|other| other["type"] == "action" && &other["action"] == refresh), "refresh_action has no matching button");
            }
        }
    }
}
