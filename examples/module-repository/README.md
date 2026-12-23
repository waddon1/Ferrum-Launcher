# Ferrum Module Repository

This directory documents the static catalogue format used by
`waddon1/Official-Ferrum-Modules`. The official catalogue is fetched from that
repository's `Mass-Effect-Module` branch; this example remains a schema/template.

## Files

- `repository.json` — public catalogue index consumed by Ferrum Core.
- `schemas/repository.schema.json` — JSON Schema for the catalogue index.
- `schemas/module-release.schema.json` — JSON Schema for per-version release metadata.

## Hosting model

The catalogue is static JSON served from the raw
`waddon1/Official-Ferrum-Modules/Mass-Effect-Module` branch. Module binaries and
release metadata are hosted as immutable GitHub Release assets in the module
repository. Source modules may be listed with an empty `versions` array and a
`build_workflow` URL before their first installable release is published.
A separate `release_workflow` URL can link to the manually dispatched publisher
that creates immutable release assets and updates the catalogue. The catalogue contains explicit asset URLs and SHA-256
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

The example catalogue is intentionally empty. The live official catalogue may
list source-only modules with a CI build link; those entries are discoverable but
cannot be installed until a verified release is published.
