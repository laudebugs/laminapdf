# `owner-password-required`

- Type: error
- Kind: `security` (the input or request was refused to protect the user or the system)

## What happened

A request to remove a file's protection, or to change its passwords or limits, came from a file that was opened with a password that restricts what the file allows. That includes the empty password a file opens with when it asks for none.

## Why

Only the owner of a protected file may lift its limits. A file opened with its permissions (owner) password may change its protection, and so may one opened with a password that already allows everything. Lamina PDF makes this check itself, before the change is applied and again when the file is saved, so no interface can skip it.

## How to fix

Ask for the file's permissions password and give it before the change (`authenticateOwner` in the SDK), or open the file with that password. If nobody has it, the protection stays.

## Example

Opening a file with its open password, which forbids copying, then removing its protection.

## Data fields

None.

## For contributors

The decisions and todos behind this code:

- [E11a](../plans/editor/e11-security-and-sanitisation.md): the plan, §2.2
- [E11c](../todos/done/E11c-remove-security.md): removing and changing protection
