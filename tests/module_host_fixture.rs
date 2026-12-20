#[path = "../src/module_system/protocol.rs"]
mod protocol_impl;
#[path = "../src/module_system/manifest.rs"]
mod manifest_impl;
#[path = "../src/module_system/host.rs"]
mod host_impl;

mod module_system {
    pub(crate) use crate::host_impl as host;
    pub(crate) use crate::manifest_impl as manifest;
    pub(crate) use crate::protocol_impl as protocol;
}

use module_system::host::ModuleProcess;
use module_system::manifest::{
    Architecture, CoreCompatibility, ModuleManifest, OperatingSystem, PlatformTarget,
};
use module_system::protocol::{ProtocolRange, ResponseOutcome};
use serde_json::Value;
use std::path::Path;

fn fixture_manifest() -> ModuleManifest {
    #[cfg(target_os = "windows")]
    let os = OperatingSystem::Windows;
    #[cfg(not(target_os = "windows"))]
    let os = OperatingSystem::Linux;

    #[cfg(target_arch = "aarch64")]
    let architecture = Architecture::Aarch64;
    #[cfg(not(target_arch = "aarch64"))]
    let architecture = Architecture::X86_64;

    ModuleManifest {
        schema_version: 1,
        id: "io.github.waddon1.minecraft".into(),
        name: "Ferrum Minecraft".into(),
        version: "0.1.0".into(),
        description: "Headless integration-test module".into(),
        protocol: ProtocolRange {
            major: 1,
            min_minor: 0,
            max_minor: 0,
        },
        core_compatibility: CoreCompatibility {
            minimum_version: "1.0.0".into(),
            maximum_version: None,
        },
        targets: vec![PlatformTarget { os, architecture }],
        entrypoint: "ferrum-minecraft-module-fixture".into(),
        permissions: vec![],
        game_ids: vec!["minecraft".into()],
    }
}

#[test]
fn host_negotiates_and_calls_headless_minecraft_module() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    runtime.block_on(async {
        let executable = Path::new(env!("CARGO_BIN_EXE_ferrum-minecraft-module-fixture"));
        let manifest = fixture_manifest();
        let mut module = ModuleProcess::start(executable, &[], &manifest, "1.0.17")
            .await
            .expect("fixture should complete protocol handshake");

        let description = module
            .request("module.describe", Value::Null)
            .await
            .expect("description RPC should succeed");
        let ResponseOutcome::Success(description) = description else {
            panic!("description RPC returned an error");
        };
        assert_eq!(description["id"], "io.github.waddon1.minecraft");
        assert_eq!(description["game_ids"][0], "minecraft");

        let instances = module
            .request("minecraft.instances.list", serde_json::json!({}))
            .await
            .expect("instance-list RPC should succeed");
        let ResponseOutcome::Success(instances) = instances else {
            panic!("instance-list RPC returned an error");
        };
        assert_eq!(instances["instances"], serde_json::json!([]));

        let unsupported = module
            .request("minecraft.instances.launch", serde_json::json!({}))
            .await
            .expect("unsupported methods should return a protocol error, not crash");
        let ResponseOutcome::Error(error) = unsupported else {
            panic!("fixture unexpectedly accepted an unsupported method");
        };
        assert_eq!(error.code, "unsupported_method");

        module
            .terminate()
            .await
            .expect("fixture should terminate cleanly");
    });
}
