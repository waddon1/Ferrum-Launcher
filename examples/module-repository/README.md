# Ferrum Module Repository

This directory is a starter template for the separate `waddon1/Ferrum-Modules`
repository. It is kept in Ferrum Launcher until that repository exists.

## Files

- `repository.json` — public catalogue index consumed by Ferrum Core.
- `schemas/repository.schema.json` — JSON Schema for the catalogue index.
- `schemas/module-release.schema.json` — JSON Schema for per-version release metadata.

## Hosting model

The catalogue is static JSON and can be served from GitHub Pages or the raw
`main` branch. Module binaries are hosted as GitHub Release assets in each
module's source repository. The catalogue contains explicit asset URLs and SHA-256
digests; the client must verify the digest before extraction.

A SHA-256 digest detects corruption or substitution relative to the catalogue, but
does not authenticate the catalogue publisher. Before enabling unattended updates,
Ferrum must verify a detached signature over the exact catalogue bytes using a
maintainer public key bundled with the application or obtained through a separately
trusted update mechanism.

## Publication rules

1. Use stable reverse-domain module IDs.
2. Never overwrite an existing version's release metadata or binary assets.
3. Publish platform-specific packages with unique names.
4. Calculate SHA-256 after the final package has been built.
5. Update the catalogue only after release assets are publicly available.
6. Keep older compatible versions available for rollback.
7. Treat all catalogue text and module metadata as untrusted display data.
8. Require explicit user approval before installing a module or granting permissions.

## Initial catalogue

The example catalogue is intentionally empty. Minecraft and Mass Effect entries
must only be added once their independently installable packages actually exist.
