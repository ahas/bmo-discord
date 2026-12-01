// The machine's road beside a served port (bmo-app-sdk's docs/transport.md): the same routes
// answered on a Unix socket standing beside the loopback port, so a caller within this machine can
// be answered there. The socket is a second road and never a reason the port stops being answered:
// where it cannot stand, the fact is said once on the console and the port goes on alone.

import { chmodSync, mkdirSync, rmSync } from "node:fs";
import { createConnection } from "node:net";
import { join } from "node:path";

import type { Server } from "bun";

type Fetch = (request: Request) => Response | Promise<Response>;

// The mode of a socket folder this process makes: entered by its own user alone.
const FOLDER_MODE = 0o700;

// The mode of the socket file: the reach the machine's other control sockets have, one user.
const SOCKET_MODE = 0o600;

function text(value: string | undefined): string {
  return (value ?? "").trim();
}

// The folder the machine's unit sockets stand in: one this deployment names, else the machine's
// runtime folder under bmo/, else /tmp/bmo; nothing where the process is pinned to TCP.
function socketFolder(): string | null {
  if (text(process.env.BMO_TRANSPORT).toLowerCase() === "tcp") {
    return null;
  }

  const named = text(process.env.BMO_SOCKET_DIR);

  if (named !== "") {
    return named.startsWith("/") ? named : null;
  }

  const runtime = text(process.env.XDG_RUNTIME_DIR);

  if (runtime.startsWith("/") && runtime !== "") {
    return join(runtime, "bmo");
  }

  return "/tmp/bmo";
}

// Whether something answers on this path now.
function answeredOn(path: string): Promise<boolean> {
  return new Promise((resolve) => {
    const probe = createConnection({ path });

    probe.once("connect", () => {
      probe.destroy();
      resolve(true);
    });
    probe.once("error", () => {
      probe.destroy();
      resolve(false);
    });
  });
}

// Stands the socket beside `port` answering `fetch`, and returns the road's server where one
// stands. A file a killed process left is taken away and the name bound again; where a live body
// answers at the name this passes silently; any other failure is one console line. The file is
// taken away again when this process ends.
export async function standSocketBeside(port: number, fetch: Fetch): Promise<Server<undefined> | null> {
  const folder = socketFolder();

  if (folder === null) {
    return null;
  }

  const path = join(folder, `${port}.sock`);
  // The road holds a call as long as the port does. bun-types lists `idleTimeout` only on the
  // port's options, though the road takes it too, so the road's options pass through the type.
  const bind = (): Server<undefined> =>
    Bun.serve({ unix: path, idleTimeout: 0, fetch } as unknown as Bun.ServeOptions<undefined>);

  try {
    mkdirSync(folder, { mode: FOLDER_MODE });
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== "EEXIST") {
      console.log(`discord: no socket road beside port ${port}: ${(error as Error).message}`);
      return null;
    }
  }

  let server: Server<undefined>;

  try {
    server = bind();
  } catch {
    // A live body holding the name is left where it stands, said nothing.
    if (await answeredOn(path)) {
      return null;
    }

    try {
      rmSync(path, { force: true });
      server = bind();
    } catch (retry) {
      console.log(`discord: no socket road beside port ${port}: ${(retry as Error).message}`);
      return null;
    }
  }

  try {
    chmodSync(path, SOCKET_MODE);
  } catch {
    // The socket stands where the machine left it; it answers either way.
  }

  process.on("exit", () => {
    try {
      rmSync(path, { force: true });
    } catch {
      // The file is already gone.
    }
  });

  return server;
}
