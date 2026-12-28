# plaud

Use a Plaud Note Pro from your own app: connect over Bluetooth, control recordings, and download, decrypt and organize them.

This project is unofficial. It is not affiliated with, endorsed by or supported by Plaud.

| Package                                                      | Use                                                                                         |
| ------------------------------------------------------------ | ------------------------------------------------------------------------------------------- |
| [`@hyperlapse122/plaud-protocol`](packages/protocol)         | Protocol, recording library, account and a simulated device. Runs in each JavaScript engine |
| [`@hyperlapse122/plaud-web`](packages/web)                   | Web Bluetooth, recording controls, downloads and live monitoring                            |
| [`@hyperlapse122/plaud-react-native`](packages/react-native) | Bluetooth and file access for React Native                                                  |
| [`@hyperlapse122/plaud-emulator`](packages/emulator)         | An emulated Note Pro for development and tests, with a command line and an HTTP API         |

The [example app for React Native](apps/example-react-native) shows what the packages can do, also without a device. The [emulator](packages/emulator) lets your own app scan, connect and record without one. It imitates the protocol and runs no firmware of the manufacturer.

## Documentation

- [Bluetooth protocol](docs/protocol.md)
- [Recording files](docs/recordings.md)
- [Account](docs/account.md)
- [Verification skills and feature matrix](docs/verification.md)
- [Contributing](CONTRIBUTING.md)

## Install

The packages are in GitHub Packages, which asks for a token also for public packages. Create a [personal access token (classic)](https://docs.github.com/en/packages/working-with-a-github-packages-registry/working-with-the-npm-registry) with the scope `read:packages`, and add this to your `.npmrc`:

```ini
@hyperlapse122:registry=https://npm.pkg.github.com
//npm.pkg.github.com/:_authToken=${GITHUB_TOKEN}
```

## Limits

- Only the Note Pro with protocol version 20 works. The packages do not install firmware and do not remove a device from its account.
- The first connection needs values from the Plaud server. [Account](docs/account.md) lists them.
- A firmware update can change the protocol.

## License

Code: [Apache License 2.0](LICENSE). Documentation: [CC BY 4.0](LICENSE-DOCS). See [NOTICE](NOTICE).
