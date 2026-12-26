import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { GattUuids } from "../../packages/protocol/dist/index.js";

export class TransportError extends Error {}
export function central(proof) {
  const child = spawn(".verification/central", [], {
    stdio: ["pipe", "pipe", "ignore"],
    env: { PATH: process.env.PATH, HOME: process.env.HOME },
  });
  let pending,
    failed,
    receive,
    lost,
    queue = Promise.resolve();
  function fail(error) {
    failed ??= error;
    pending?.reject(failed);
    lost?.(failed);
  }
  child.on("error", () => fail(new TransportError("helper unavailable")));
  child.stdin.on("error", () => fail(new TransportError("pipe closed")));
  const exit = new Promise((resolve) =>
    child.once("close", () => {
      fail(new TransportError("helper closed"));
      resolve();
    }),
  );
  createInterface({ input: child.stdout }).on("line", (line) => {
    try {
      const msg = JSON.parse(line);
      if (msg.event === "value") {
        receive?.(Uint8Array.from(Buffer.from(msg.data, "base64")));
        return;
      }
      if (msg.event === "lost") {
        fail(new TransportError("link lost"));
        return;
      }
      if (!pending) throw new Error();
      if (msg.ok) pending.resolve(msg);
      else
        pending.reject(
          new TransportError(/^[a-zA-Z_-]{1,48}$/.test(msg.error) ? msg.error : "native error"),
        );
      pending = undefined;
    } catch {
      fail(new TransportError("invalid helper message"));
    }
  });
  function request(op, fields = {}) {
    const next = queue.then(async () => {
      if (failed) throw failed;
      const timer = setTimeout(() => {
        fail(new TransportError(op + " timeout"));
        child.kill();
      }, 25000);
      try {
        return await new Promise((resolve, reject) => {
          pending = { resolve, reject };
          child.stdin.write(JSON.stringify({ op, ...fields }) + "\n");
        });
      } finally {
        clearTimeout(timer);
      }
    });
    queue = next.catch(() => {});
    return next;
  }
  return {
    request,
    async stop() {
      await queue;
      child.stdin.end();
      const timer = setTimeout(() => child.kill("SIGKILL"), 3000);
      await exit;
      clearTimeout(timer);
    },
    async connect(id) {
      await request("connect", { id });
      proof("connect");
      let subscribed = false,
        closed = false;
      async function unsubscribe() {
        if (!subscribed) return;
        subscribed = false;
        await request("unsubscribe");
        proof("unsubscribe");
        receive = lost = undefined;
      }
      return {
        async discover() {
          const { readable } = await request("discover");
          proof("discovery");
          if (readable) {
            await request("read");
            proof("read");
          } else proof("read", "N/A");
        },
        async subscribe(service, uuid, onValue, onError) {
          if (service !== GattUuids.service || uuid !== GattUuids.notify)
            throw new TransportError("notify UUID");
          receive = onValue;
          lost = onError;
          await request("subscribe");
          subscribed = true;
          proof("subscribe");
          return unsubscribe;
        },
        async writeCharacteristic(service, uuid, data) {
          if (service !== GattUuids.service || uuid !== GattUuids.write)
            throw new TransportError("write UUID");
          await request("write", { data: Buffer.from(data).toString("base64") });
        },
        async disconnect() {
          if (closed) return;
          closed = true;
          try {
            await unsubscribe();
          } finally {
            await request("disconnect");
            proof("disconnect");
          }
        },
      };
    },
  };
}
