# Ferrum module permission contract

This document defines the permission model required before Aurora 2.0 can connect to real module installation and update operations.

## User experience

Every module installation and every module update starts with one permission-review dialog.

The dialog must:
- Identify the module and the version being installed.
- List every capability that version declares for normal operation.
- Explain what each capability does, why it is needed, and the exact resource scope.
- Highlight newly added or expanded permissions on updates.
- Offer exactly two primary outcomes: **Accept and install/update** or **Decline**.
- Start no download, extraction, installation, migration or update mutation until the user accepts.
- Cancel cleanly when the user declines. Do not partially install, silently reduce permissions, or ask a chain of follow-up permission questions.

Show the review on every install/update, including when the permission set is unchanged. A previous approval must not silently skip the review for a later operation.

## Manifest contract

Permission declarations are part of the signed/validated module manifest and must be readable before installation begins. The schema is versioned independently from the module package format.

Illustrative shape (capability names and fields are a contract proposal, not yet an implemented schema):

```json
{
  "permissions_schema": 1,
  "permissions": [
    {
      "id": "filesystem.read_write",
      "reason": "Install and update files inside the selected game directory.",
      "scope": {
        "kind": "user_selected_game_directory"
      }
    },
    {
      "id": "network.connect",
      "reason": "Download module metadata and installation payloads.",
      "scope": {
        "hosts": ["declared.example"]
      }
    },
    {
      "id": "process.launch",
      "reason": "Start the game using its configured runtime.",
      "scope": {
        "kind": "configured_game_runtime"
      }
    }
  ]
}
```

Requirements:
- Reject malformed, unsupported or unverifiable permission declarations before showing an approval prompt.
- No wildcard filesystem roots, unrestricted network access, arbitrary shell execution, or undeclared capabilities.
- Resolve user-selected paths through Ferrum's trusted directory-selection flow; do not let a module choose a broader path than the user approved.
- Network scopes should name the required service hosts. Redirects must be checked against the approved scope.
- Process launch should use a constrained executable and argument model, not arbitrary shell strings.
- Module credentials and account tokens must be accessed through Ferrum-owned brokers; modules must not receive raw secrets by default.
- Unknown capability identifiers fail closed.

## Approval and enforcement

The UI approval is not the security boundary. Ferrum Core's module host must:
1. Validate the manifest and produce a normalized permission set.
2. Render the complete set in the review dialog.
3. On acceptance, record an approval for the exact module identity, version and normalized permission set.
4. Bind the approved capabilities to the installation and runtime context.
5. Enforce every filesystem, network, process and secret-access request through host-controlled APIs.
6. Deny undeclared requests and report which capability was denied.
7. Revoke grants when the module is uninstalled; re-evaluate them on every update.

If an update adds a permission or broadens a scope, make that difference especially visible. Acceptance of the update approves the new declared set. Declining leaves the currently installed version and its existing grants unchanged.

## Operating-system boundaries

Ferrum approval does not override Flatpak, Linux filesystem permissions, portals, or other operating-system controls. If the approved operation needs an OS-level permission, request it through the appropriate OS mechanism after the user accepts the Ferrum review. Explain any additional OS prompt in the review so the user is not surprised.

A Ferrum approval must never be presented as proof that the OS has granted access.

## Required tests

- The full permission list is visible before any install/update side effect.
- Accept proceeds with the exact reviewed module version and permission set.
- Decline performs no installation/update mutation and preserves the installed version.
- Every update presents a review, even if permissions are unchanged.
- Added permissions and broader scopes are clearly highlighted.
- Tampered, malformed, unknown or missing declarations fail closed.
- Runtime attempts outside the approved scope are blocked by the host.
- Revoking/uninstalling removes the relevant grants.
- Flatpak/OS restrictions remain effective after Ferrum approval.
