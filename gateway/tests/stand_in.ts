// What the gateway's tests stand their stand-ins up with. Bun shares a module's state between test files, so this
// holds functions alone.

import type { DiscordRoad } from "../src/bot_lines";
import { discordConfig } from "../src/config";
import { Service } from "../src/seam";

import type { DiscordConfig } from "../src/config";
import type { Store } from "../src/store";

// Points the gateway at a stand-in Discord listening on `apiPort`, as the bot `botToken` names.
export function standInEnvironment(apiPort: number | undefined, botToken: string): void {
  Object.assign(process.env, {
    BMO_DISCORD_API_URL: `http://127.0.0.1:${apiPort}`,
    BMO_DISCORD_TOKEN: botToken,
    BMO_DISCORD_SENDER_NAME: "tester",
  });
}

export function config(): DiscordConfig {
  const read = discordConfig();

  if (read === null) {
    throw new Error("the test's environment sets the bot token");
  }

  return read;
}

// The road to a stand-in service listening on `port`.
export function serviceAt(port: number | undefined): Service {
  return new Service(`http://127.0.0.1:${port}`, "example-route-token");
}

export function road(archive: Store, servicePort: number | undefined): DiscordRoad {
  return { discord: config(), archive, service: serviceAt(servicePort) };
}

// A stand-in service that takes every hand-over as new.
export function acceptingService() {
  return Bun.serve({
    hostname: "127.0.0.1",
    port: 0,
    async fetch(request) {
      return Response.json(await request.json(), { status: 201 });
    },
  });
}
