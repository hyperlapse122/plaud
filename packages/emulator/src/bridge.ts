import { randomUUID } from "node:crypto";
import { type BleConnection, GattUuids } from "@hyperlapse122/plaud-protocol";
import type { WebSocket } from "ws";
import type { NoteProEmulator } from "./emulator.js";
import {
  ATT_HEADER_SIZE,
  type ClientMessage,
  MAX_MTU,
  MIN_MTU,
  type ServerMessage,
  type WireErrorCode,
  encodeMessage,
  parseClientMessage,
} from "./wire.js";

const DEVICE_ID = "emulated-note-pro";
const ADVERTISING_INTERVAL_MS = 1000;
const PING_INTERVAL_MS = 15_000;
const CLOSE_TIMEOUT_MS = 500;

class RequestError extends Error {
  constructor(
    readonly code: WireErrorCode,
    message: string,
  ) {
    super(message);
  }
}

/** One WebSocket. It stands for one phone. */
interface Phone {
  readonly socket: WebSocket;
  isScanning: boolean;
  hasAnsweredPing: boolean;
}

interface Connection {
  readonly id: string;
  readonly phone: Phone;
  readonly link: BleConnection;
  mtu: number;
  isSubscribed: boolean;
}

/** Carries the bytes of the characteristics between WebSockets and the device, without a look at their meaning. */
export class GattBridge {
  private readonly phones = new Set<Phone>();
  /** The device takes one phone at a time. */
  private connection: Connection | null = null;
  private readonly timers: readonly NodeJS.Timeout[];
  private readonly stopListening: () => void;

  constructor(private readonly emulator: NoteProEmulator) {
    this.timers = [
      setInterval(() => this.advertise(), ADVERTISING_INTERVAL_MS).unref(),
      setInterval(() => this.ping(), PING_INTERVAL_MS).unref(),
    ];
    this.stopListening = emulator.onEvent(({ kind }) => {
      // The phone that lost the device hears of the loss first.
      if (kind === "disconnected") queueMicrotask(() => this.advertise());
    });
  }

  accept(socket: WebSocket): void {
    const phone: Phone = { socket, isScanning: false, hasAnsweredPing: true };
    this.phones.add(phone);
    socket.on("pong", () => (phone.hasAnsweredPing = true));
    // `close` follows each error.
    socket.on("error", () => undefined);
    socket.on("close", () => {
      this.phones.delete(phone);
      if (this.connection?.phone !== phone) return;
      const { link } = this.connection;
      this.connection = null;
      void link.disconnect();
    });
    let previous = Promise.resolve();
    socket.on("message", (data: Buffer, isBinary) => {
      previous = previous.then(() => this.answer(phone, isBinary ? "" : data.toString("utf8")));
    });
  }

  close(): void {
    for (const timer of this.timers) clearInterval(timer);
    this.stopListening();
    for (const { socket } of this.phones) {
      socket.close(1001);
      const timer = setTimeout(() => socket.terminate(), CLOSE_TIMEOUT_MS);
      socket.once("close", () => clearTimeout(timer));
    }
  }

  private async answer(phone: Phone, text: string): Promise<void> {
    const parsed = parseClientMessage(text);
    if (!parsed.ok) {
      const { requestId, problem } = parsed;
      return send(phone, { type: "error", requestId, code: "bad_message", message: problem });
    }
    const { requestId } = parsed.message;
    try {
      await this.handle(phone, parsed.message);
    } catch (error) {
      const { code, message } =
        error instanceof RequestError
          ? error
          : { code: "internal" as const, message: "the emulator failed" };
      send(phone, { type: "error", requestId, code, message });
    }
  }

  private async handle(phone: Phone, message: ClientMessage): Promise<void> {
    const type = "response";
    const { requestId, type: command } = message;
    switch (message.type) {
      case "scan_start":
        phone.isScanning = true;
        send(phone, { type, requestId, command: message.type });
        return this.advertise(phone);
      case "scan_stop":
        phone.isScanning = false;
        return send(phone, { type, requestId, command: message.type });
      case "connect": {
        const { id, mtu } = await this.connect(phone, message.deviceId);
        return send(phone, { type, requestId, command: message.type, connectionId: id, mtu });
      }
      case "disconnect": {
        const connection = this.connectionOf(phone, message.connectionId);
        this.connection = null;
        await connection.link.disconnect();
        return send(phone, { type, requestId, command: message.type });
      }
      case "request_mtu": {
        const connection = this.connectionOf(phone, message.connectionId);
        connection.mtu = Math.min(MAX_MTU, message.mtu);
        return send(phone, { type, requestId, command: message.type, mtu: connection.mtu });
      }
      case "subscribe": {
        const connection = this.connectionOf(phone, message.connectionId);
        requireCharacteristic(message, GattUuids.notify);
        connection.isSubscribed = message.enable;
        return send(phone, { type, requestId, command: message.type });
      }
      case "write": {
        const connection = this.connectionOf(phone, message.connectionId);
        requireCharacteristic(message, GattUuids.write);
        await this.write(connection, message.data);
        return send(phone, { type, requestId, command: message.type });
      }
      default: {
        const unknown: never = message;
        throw new Error(`unhandled command ${command} ${String(unknown)}`);
      }
    }
  }

  private async connect(phone: Phone, deviceId: string): Promise<Connection> {
    const link = deviceId === DEVICE_ID ? this.emulator.connect() : null;
    if (!link) throw new RequestError("device_unavailable", "the device does not advertise");
    const connection: Connection = {
      id: randomUUID(),
      phone,
      link,
      mtu: MIN_MTU,
      isSubscribed: false,
    };
    this.connection = connection;
    await link.subscribe(
      GattUuids.service,
      GattUuids.notify,
      (data) => this.notify(connection, data),
      ({ message }) => {
        if (this.connection === connection) this.connection = null;
        send(phone, { type: "disconnected", connectionId: connection.id, reason: message });
      },
    );
    return connection;
  }

  private connectionOf(phone: Phone, id: string): Connection {
    const { connection } = this;
    if (connection?.id !== id || connection.phone !== phone)
      throw new RequestError("stale_connection", "the connection does not exist any more");
    return connection;
  }

  private async write(connection: Connection, data: Uint8Array): Promise<void> {
    const limit = connection.mtu - ATT_HEADER_SIZE;
    if (data.length > limit)
      throw new RequestError(
        "mtu_exceeded",
        `the write has ${data.length} bytes, and the MTU allows ${limit}`,
      );
    try {
      await connection.link.writeCharacteristic(GattUuids.service, GattUuids.write, data);
    } catch {
      // Over the air, the write itself succeeds also when the device cannot read the packet.
      this.emulator.record({ kind: "write_ignored", length: data.length });
    }
  }

  private notify(connection: Connection, data: Uint8Array): void {
    if (!connection.isSubscribed) return;
    const sent = data.subarray(0, connection.mtu - ATT_HEADER_SIZE);
    if (sent.length < data.length)
      this.emulator.record({
        kind: "notification_cut",
        length: data.length,
        sent: sent.length,
      });
    send(connection.phone, {
      type: "notification",
      connectionId: connection.id,
      service: GattUuids.service,
      characteristic: GattUuids.notify,
      data: sent,
    });
  }

  private advertise(only?: Phone): void {
    const scanning = [...(only ? [only] : this.phones)].filter((phone) => phone.isScanning);
    const manufacturerData = scanning.length > 0 ? this.emulator.device.advertisement() : null;
    if (!manufacturerData) return;
    for (const phone of scanning)
      send(phone, { type: "advertisement", deviceId: DEVICE_ID, manufacturerData });
  }

  private ping(): void {
    for (const phone of this.phones) {
      if (!phone.hasAnsweredPing) {
        phone.socket.terminate();
        continue;
      }
      phone.hasAnsweredPing = false;
      phone.socket.ping();
    }
  }
}

function send({ socket }: Phone, message: ServerMessage): void {
  if (socket.readyState === socket.OPEN) socket.send(encodeMessage(message));
}

function requireCharacteristic(
  { service, characteristic }: { readonly service: string; readonly characteristic: string },
  expected: string,
): void {
  if (service.toLowerCase() !== GattUuids.service || characteristic.toLowerCase() !== expected)
    throw new RequestError(
      "unknown_characteristic",
      "the device has no such characteristic for this command",
    );
}
