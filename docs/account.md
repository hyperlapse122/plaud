# Account

The device accepts a phone only with values from the Plaud server. A program needs the server once, and can store the values for later connections. This document is unofficial.

Sign in only with your own account. Store the values like a password, because they open the device and the recordings.

| Value                          | Request                                                                                                        |
| ------------------------------ | -------------------------------------------------------------------------------------------------------------- |
| Account id and access token    | `POST /user-app/no-auth/auth/access-token` with the form fields `username`, `password` and `client_id=android` |
| Signature of the serial number | `POST /device-app/device/sn-sign` with `{"sns": ["<serial>"]}`                                                 |
| RSA key pair of the account    | `POST /device-app/e2ee/gen_key`                                                                                |
| Registration of a device       | `POST /device-app/device/check-sn-info` with `{"sn", "model"}` reads it                                        |
| Newest firmware version        | `GET /device-app/device/version/<model>?version_code=<version>`                                                |

The first host is `https://api.plaud.ai`. A sign-in reply with status -302 names the host for the region of the account in `data.domains.api`. Other requests have the header `Authorization: Bearer <access token>`.

## Response key

The server answers the requests for the signature and for the key pair only with the header `X-Encrypt-Response: 1`, and it encrypts these two replies as [Fernet](https://github.com/fernet/spec/blob/master/Spec.md) tokens. A client needs the response key to read them. This repository and its packages do not contain that key.

`AccountClient` takes it as the option `responseKey`. Without it, `signSerial` and `getKeyPair` throw a `ResponseKeyMissingError`, and a program can work only with stored values or with the simulated device.
