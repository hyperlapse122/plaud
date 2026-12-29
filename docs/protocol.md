# Bluetooth protocol of the Plaud Note Pro

This unofficial reference records the protocol 20 layout used by [plaud-protocol](../crates/plaud-protocol). The [historical verification](verification-results.md) includes observations from one Plaud Note Pro with firmware V67585. Some fields and replies are inferred from the legacy client and device model. Behavior can differ on other firmware.

All integers are little-endian. `u24` is an integer of 3 bytes. A **session id** identifies a recording. It is the start time in Unix seconds, UTC.

## Find a device

The device advertises manufacturer data for company id `0x005D`. After the company id follow 23 bytes:

| Offset | Type    | Meaning                                             |
| ------ | ------- | --------------------------------------------------- |
| 0      | u8      | 2, the length of the project code                   |
| 1      | u16     | Project code. A Note Pro has 881 or 883             |
| 3      | u8      | 4, the length of the version                        |
| 4      | char    | `V`                                                 |
| 5      | u24     | Firmware version, for example 67585                 |
| 8      | u8      | 8, the length of the serial number                  |
| 9      | 8 bytes | Serial number, two digits in each byte              |
| 18     | u16     | Protocol version, 20                                |
| 21     | u8      | 1 when the next byte is valid                       |
| 22     | u8      | 1 when the device belongs to an account, 0 when not |

The device stops advertising while a phone is connected.

## Connect

| Item                  | UUID                                   |
| --------------------- | -------------------------------------- |
| Service               | `00001910-0000-1000-8000-00805f9b34fb` |
| Notify, device to app | `00002bb0-0000-1000-8000-00805f9b34fb` |
| Write, app to device  | `00002bb1-0000-1000-8000-00805f9b34fb` |

Select the service by UUID. Before handing the link to the SDK, negotiate an MTU of at least 244 where the platform exposes MTU negotiation. Prefer 517 when supported. Subscribe to notifications on `2bb0` and send packets through `2bb1`. The native adapter passes manufacturer data to the SDK with the company ID included.

A connection needs three values. [Account](account.md) explains where they come from:

- The signature of the serial number.
- The RSA key pair of the account.
- The account id.

### Exchange the keys

Key packets have no encryption:

| Offset | Type            | Meaning                      |
| ------ | --------------- | ---------------------------- |
| 0      | u16             | Type                         |
| 2      | u8              | Number of packets            |
| 3      | u8              | Index of this packet, from 0 |
| 4      | up to 100 bytes | Part of the data             |

1. Send the signature with type `0xFE10`.
2. The device answers in one of two ways:
   - Type `0xFE11` asks for the public key. Send it as PEM text with type `0xFE12`, in 507 bytes at most.
   - Type `0xFE12` has the session keys, because the device knows the public key already.
3. Join the packets of type `0xFE12` by their index, and decrypt the 256 bytes with the private key (RSA, PKCS#1 v1.5).

The result has 80 bytes:

| Offset | Size | Meaning                                                                       |
| ------ | ---- | ----------------------------------------------------------------------------- |
| 0      | 32   | Key                                                                           |
| 32     | 12   | Nonce                                                                         |
| 44     | 12   | Additional authenticated data                                                 |
| 56     | 24   | The text `PLAUD.AI`, encrypted with the three values above. Use it as a check |

### Encrypt the frames

After the key exchange, each packet in both directions is the ChaCha20-Poly1305 encryption of a sequence number (u32) and a frame. The key, the nonce and the additional data stay the same for the session. Each side counts its own packets up. A new connection needs new keys.

### Name the account

Send command 1 with the bytes `02 00 00` and the account id, filled with the character `0` to 32 bytes. Do this within 15 seconds after the connection. A device that belongs to another account does not answer.

The first account that connects to a device without an account becomes its owner.

## Frames

The first byte of a frame is its type:

| Type | Layout                                            | Use                       |
| ---- | ------------------------------------------------- | ------------------------- |
| 1    | `01`, command u16, payload                        | Requests, replies, events |
| 2    | `02`, session id u32, offset u32, length u8, data | Recording data            |

The device drops a request that it does not know, so use a time limit for each request.

## Commands

All offsets count from the start of the frame, so the payload starts at offset 3.

| Request | Purpose                                     | Request payload                                                          | Reply                                                                                                                                         |
| ------- | ------------------------------------------- | ------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------- |
| 1       | Name the account                            | See above                                                                | 1: status u8 @3 (0 is accepted), protocol version u16 @4, time zone hours i8 @6 and minutes i8 @7, version letter @12, version number u24 @13 |
| 3       | Read the state                              | none                                                                     | 3: session id of the active recording u32 @11, or 0. Find My token u8 @15: 1 when stored                                                      |
| 4       | Set the clock                               | time u32, time zone hours i8, minutes i8                                 | 4: the same values                                                                                                                            |
| 6       | Read the storage                            | none                                                                     | 6: free bytes u64 @3, total bytes u64 @11                                                                                                     |
| 8       | Read or write a setting                     | 1 to read or 2 to write u8, setting u16, value u32 for a write           | 8: setting u16 @3, value u32 @5                                                                                                               |
| 9       | Read the battery                            | none                                                                     | 9: charger connected u8 @3, percent u8 @4                                                                                                     |
| 20      | Start a recording                           | `01 00`                                                                  | 20: recording state                                                                                                                           |
| 21      | Pause a recording                           | session id u32, 0 u8                                                     | 21: recording state                                                                                                                           |
| 22      | Resume a recording                          | session id u32, 0 u8                                                     | 22: recording state                                                                                                                           |
| 23      | Stop a recording                            | `01 00`                                                                  | 23: session id u32 @3, file exists u8 @8, file size u32 @9                                                                                    |
| 26      | List the recordings                         | request id u32, start u32, 0 u8                                          | 26: recording list                                                                                                                            |
| 28      | Send a recording                            | session id u32, start offset u32, end offset u32                         | 28: session id u32 @3, status u8 @7 (0 is accepted)                                                                                           |
| 29      | Stop sending                                | none                                                                     | 30                                                                                                                                            |
| 30      | Move a recording to the trash of the device | session id u32                                                           | 31: session id u32 @3, status u8 @7 (0 is success)                                                                                            |
| 103     | Set the USB disk mode                       | 0 turns the disk on, 1 turns it off                                      | 103: the same byte @3. Works at the next cable connection                                                                                     |
| 107     | Set the device name                         | UTF-8 text, filled with zero bytes to 32 bytes. 31 bytes of text at most | 108: name @3                                                                                                                                  |
| 108     | Read the device name                        | none                                                                     | 108: name @3                                                                                                                                  |
| 128     | Remove the Find My pairing                  | none                                                                     | none. The device restarts                                                                                                                     |

Send command 4 at each connection, because the device names recordings after its clock.

### Recording state

Replies 20, 21 and 22 have the session id (u32 @3), the file size (u32 @7) and a status (u8 @11).

| Status | Start and resume                   | Pause                              |
| ------ | ---------------------------------- | ---------------------------------- |
| 0      | The recording runs                 | The recording is paused            |
| 1      | The storage is almost full         | It was paused before               |
| 2      | A computer uses the USB disk       | The id is not the active recording |
| 3      | The microphone did not start       | No recording is active             |
| 4      | A recording runs already           |                                    |
| 6      | The id is not the paused recording |                                    |
| 7      | The battery is empty               |                                    |
| 8      | The device updates itself          |                                    |

A recording continues when the connection drops. A paused recording ends and is saved. Recordings stop a file transfer.

### Recording list

Reply 26 has the total number of recordings (u16 @7), the index of its first entry (u16 @9), and entries of 10 bytes from offset 11: session id u32, file size u32, and two trailing bytes whose meaning is unconfirmed. A long list comes in several frames. The device sends no list while a recording is active or while a computer uses the USB disk.

### Settings

| Setting | Meaning                   | Values                                                     |
| ------- | ------------------------- | ---------------------------------------------------------- |
| 27      | Find My                   | 0 off, 1 waits for pairing, 2 paired, 3 paired and stopped |
| 32      | Recording mode            | 0 normal, 1 low power, 2 automatic                         |
| 49      | Beacon that wakes the app | 0 off, 1 on                                                |

The device answers with the value `0xFFFFFFFF` for a setting that it does not have.

## Download a recording

1. Send command 28 with the session id, a start offset and the file size as the end offset.
2. Read the frames of type 2, and check that each offset continues the file.
3. A frame of type 2 with the offset `0xFFFFFFFF` ends the data. Its data byte is 1 when the range is complete, and another value when the device stopped the transfer.
4. Event 29 with the session id follows a complete transfer.
5. Send command 29 at the end, also after an error.

After an interruption, continue with the number of bytes that you have as the start offset. [Recordings](recordings.md) describes the file.

## Events

The device sends these frames without a request:

| Command        | Meaning                                                                                                            |
| -------------- | ------------------------------------------------------------------------------------------------------------------ |
| 9              | The battery level or the charger changed                                                                           |
| 20, 21, 22, 23 | Somebody started, paused, resumed or stopped a recording. The layout is that of the reply                          |
| 29             | A file transfer is complete                                                                                        |
| 138            | The device asks whether the app is there. Answer with command 138 and the bytes `FF 08`, or the device disconnects |

An event can arrive between a request and its reply. The legacy implementation also identified command 19 as an event. Its payload and meaning remain unconfirmed.
