// A deployment's one-off settling of the store, run by the service's `settle-settings` before a release goes
// live (docs/boundary-api.md, 「Settings from an earlier release」): a DM channel an earlier release's settings
// named as one person's is written down as that person's private room, the way the socket writes down any
// person's DM once it hears a line in it, so the room answers at once rather than after the next line. Every
// value is an id, never a secret; the store is opened, written and read back, and nothing else is touched.

import { parseArgs } from "node:util";
import { Store } from "./store";

const discordKey = "discord";

const { values } = parseArgs({
  args: Bun.argv.slice(2),
  options: {
    data: { type: "string" },
    channel: { type: "string" },
    person: { type: "string" },
  },
  strict: true,
});

const { data, channel, person } = values;

if (data === undefined || channel === undefined || person === undefined) {
  console.error("settle: --data, --channel and --person are all needed");
  process.exit(2);
}

const store = new Store(data, async () => {});

try {
  const chatId = await store.providerNumbers().providerChatId(discordKey, channel, "");
  const senderId = await store.providerNumbers().providerSenderId(discordKey, person);

  await store.chats().setPrivateRoom(discordKey, chatId, senderId);

  const held = await store.chats().privateRoomsOf(discordKey, senderId);

  if (!held.includes(chatId)) {
    console.error(`settle: room ${chatId} did not read back as person ${senderId}'s private room`);
    process.exit(1);
  }

  console.log(`settle: room ${chatId} is person ${senderId}'s private room`);
} finally {
  store.close();
}
