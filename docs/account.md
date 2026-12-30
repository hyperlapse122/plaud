# Account

This page describes the internal `plaud-account` crate and the account service. In an app, call `signIn` and `exportSecrets` on `PlaudClient`, or `sign_in` and `export_secrets` in Rust.

Use the `plaud-account` crate with accounts and devices you own or have permission to manage. The crate uses an unofficial Plaud API. Run its synchronous methods off the UI thread.

## Sign in and reconnect

1. Call `Account::sign_in(email, password, response_key)`. Supply a 32-byte Fernet response key encoded as base64url. The SDK does not supply a production response key.
2. Save the serialized `Account` in your platform's secure storage. It contains the account ID, RSA key pair, API origin, access token, and response key. The public key uses SPKI DER. The private key uses PKCS#8 DER.
3. Call `account.sign_serial(serial)` when you select a device. Save the returned signature bytes in secure storage with the serial and account ID. Keep the signature only for the account and serial that received it.
4. Before binding an unregistered device, obtain the owner's permission. Check registration with `account.is_registered(serial, model)`. Use `account.register_device(serial, name, model, version_code)` to bind the device.

On reconnect, load the account and device signature from secure storage. Pass the account ID, signature bytes, and DER keys to `plaud_protocol::Credentials`. Reconnecting this way requires no password or cloud request. Remove the saved account and device signature when the user signs out.

`account.firmware_version(model, current)` returns the newest version label and numeric version code. The method performs a metadata lookup.

## Request and response format

| Operation | Request |
| --- | --- |
| Sign in | `POST /user-app/no-auth/auth/access-token` with the form fields `username`, `password`, and `client_id=android` |
| Retrieve the RSA key pair | `POST /device-app/e2ee/gen_key` |
| Request a serial signature | `POST /device-app/device/sn-sign` with `{"sns":["<serial>"]}` |
| Read registration | `POST /device-app/device/check-sn-info` with `sn` and `model` |
| Bind a device | `POST /device-app/device/bind` with `sn`, `name`, `model`, and the decimal string `version_number` |
| Look up a firmware version | `GET /device-app/device/version/<model>?version_code=<current>` with `app-versionNumber: 4.8.0` |

Sign-in starts at `https://api.plaud.ai`. A reply with status `-302` can specify a regional API origin at `data.domains.api`. The client accepts one such handoff to an HTTPS subdomain of `plaud.ai` on the default port. It rejects HTTP redirects.

After sign-in, the client uses the access token as a bearer token. It sends `X-Encrypt-Response: 1` for the key-pair and signature requests and uses the response key to open [Fernet replies](https://github.com/fernet/spec/blob/master/Spec.md).

## Read-only firmware checks

The SDK sends the current recorder version to the existing account metadata query. It returns a label only when the offered numeric build exceeds the connected build. An HTTP or service status of 401 becomes `SignedOut` so both apps can prompt for sign-in. Other service and transport errors remain account errors. This operation never retrieves update bytes. See [version labels and source limits](firmware.md).

### Observed Note Pro metadata

On December 30, 2026 an owner-authorized session followed the regional sign-in flow above. The regional origin for that session was `https://api-apne1.plaud.ai`. The version request was `GET /device-app/device/version/881?version_code=V67585` with bearer authorization and the app version header listed above. The service returned `V67585` again, along with `download_url` and `bin_md5`. The separate authorized client downloaded the update from the returned Plaud OTA location and verified the bytes against that checksum. See [release metadata and local verification](firmware.md#observed-release-and-integrity). No login, token or update bytes are needed in this repository.

The Rust account decoder selects only the version label and number. The SDK exposes neither a package URL nor a checksum or download operation. A blank update result in either example means the build is current. It does not imply that the service has no update file.
