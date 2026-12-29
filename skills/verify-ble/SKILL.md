---
name: verify-ble
description: Verify the native Plaud examples against an approved physical Note Pro over Bluetooth.
---

# Physical Bluetooth verification

Follow the [native phone setup](../verify/SKILL.md) with a bound Note Pro and the owner's approval. Connect one Bluetooth client at a time. Record the firmware and protocol version when observable. Disable automatic downloads and work with recordings created for this run. Use approved account access. Stop if the device requests registration.

Start with [link](features/link.md) and [status](features/status.md). Then use [record](features/record.md) and [transfer](features/transfer.md) if the recorder is idle and the owner approves a new recording. Leave device deletion, reset, unbinding, and firmware updates outside this run.

Log each observed result with its platform, app revision, and evidence. Mark direct GATT discovery, subscription, frame bytes, and transfer checksums as unverified unless you observed them directly with an approved development trace. Keep evidence under ignored `.verification/` and omit raw Bluetooth logs, device identifiers, credentials, and audio. See the [historical results](../../docs/verification-results.md) for the former standalone Mac probe.
