# Shared FME Installation Registry

The installation registry is a Ferrum Core service shared by every installed game module. Its implementation is in `src/installation_registry.rs`; the host module client owns the bridge and persists the data under the active Ferrum data root in `installation-registry.json`.

## Ownership

- **Ferrum Core / FME Base:** persistent registry, schema validation, installation history, SHA-256 receipts, safe filesystem snapshots, verification reports and atomic persistence.
- **Game modules:** identify their own components and installation roots, read upstream version metadata, and report completed installation/update events or request verification.
- **Updaters:** remain module-owned. The registry does not download, patch, install or modify game files.

The registry keys each record by module ID, component ID and canonical installation root. Each receipt records its current version/source, timestamps, version history and managed-file hashes. An empty `scope_paths` means the entire installation root is managed. A non-empty scope records only those relative file paths; this is important for components such as MilanHost that share an LMP directory but must not claim ownership of the entire game.

## Module response contract

The module adds optional host metadata to the normal successful RPC response. Core consumes and removes these fields before returning the response to the UI or typed caller:

```json
{
  "result": "normal module response fields",
  "fme_installation_events": [
    {
      "component_id": "lmp",
      "installation_root": "/absolute/path/to/LMP",
      "version": "1.1.1",
      "source": "ferrum_me3tweaks_classic_incremental_updater"
    }
  ],
  "fme_installation_queries": [
    {
      "component_id": "lmp",
      "installation_root": "/absolute/path/to/LMP",
      "observed_version": "1.1.1"
    }
  ]
}
```

Events are recorded only after the module reports a successful installation/update. Queries are read-only. Core returns a separate `installation_tracking` object containing `recorded`, `verified` and `errors`. A registry write/verification error is reported there and does not turn a successful game update into a failed update. Malformed event metadata is rejected from tracking, not used to change the module's normal result.

The module ID always comes from the validated installed manifest, never from module-supplied event data. Paths are canonicalized and checked; symlink-containing trees, special files, traversal paths, duplicate paths and oversized snapshots are refused.

## Mass Effect compatibility

The Mass Effect module uses the same contract without linking against Ferrum Core's Rust crate or changing its existing RPC protocol:

- LMP version detection remains based on upstream `_metacmm.txt` / `ModDesc.ini`.
- A successful ME3Tweaks-compatible incremental update emits an LMP event scoped to the exact managed file paths in the reviewed upstream update manifest. Unrelated user-installed files are not claimed.
- LMP inspect/update-check operations emit read-only LMP verification queries against the previously recorded manifest file set.
- MilanHost update events and verification queries scope tracking to `Binaries/Win64/ASI/LMPMilanHost-v{version}.asi`; they do not claim ownership of other ASI plugins or the rest of LMP.
- LMP and MilanHost continue to update independently. LMP may still replace MilanHost as part of an LMP release; the next verification reports the resulting MilanHost version/file state.

This contract is optional for older modules: responses without the FME metadata fields are passed through unchanged. It therefore does not break existing protocol 1.0 modules.
