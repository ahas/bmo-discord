# The Discord provider's boundary

This document is the boundary of `bmo-discord`: every route it serves, every call it makes on another unit,
the seam between its two processes, and the configuration it reads. A unit reaches this provider only across
it, and the provider reaches another unit only by the calls below. `docs/api.md` is the fixed form of the API
stated here, and `docs/openapi.json` is that API in machine form.

The provider is two processes of one repository:

- **the service**, the Rust package at the root. It is the chat provider bmo-chat's contract describes: it
  declares the provider, runs the `discord-markdown` dialect, serves the protocol's provider routes and hands
  what its rooms say to the receiver. It is the only process another unit talks to.
- **the gateway**, the bun package in `gateway/`. It holds the bot account's gateway socket, the one account it
  holds, and makes every REST call to Discord: it reads the rooms, performs the sends, answers the
  room questions, lists a room's members and keeps the provider's own numbers (`docs/discord.md`,
  「Numbering」). Only the service calls it, over the loopback.

```mermaid
flowchart LR
  Rx[the receiving side] -->|provider routes| S[service]
  S -->|messages, typing marks, presence| Rx
  S -->|seam: health, hearing, sends, rooms, numbers| G[gateway]
  G -->|seam: messages, typing marks, presence| S
  G -->|gateway socket, REST| DC[Discord]
  S -->|target, runs, file| N[node service]
  N -->|hub| P[discord-person on a person's node]
  P -->|REST and gateway socket as the person's account| DC
  S -->|seam: person-heard| G
```

The service is also what reaches a person's own account: the call is run on the node their messenger account
names, by the program this release carries, through the node service (`docs/people.md`). The gateway holds every
number that call needs and makes none of those calls itself.

## Routes served

### The chat protocol's provider routes

Every provider route of bmo-chat's `docs/protocol.md`, served by bmo-chat's provider server exactly as the
protocol and its `docs/openapi/provider.json` state them, under `BMO_DISCORD_ROUTE_TOKEN` or the key of a unit
the account service admits (「Callers」). This repository adds no public route beside them.

### This repository's own routes

The routes the gateway calls, stated with the seam (「The service's routes, called by the gateway」). They are on
the loopback and take the route token alone (「Callers」).

## Calls made on the node service

The person road runs one call as one command on the node the person's messenger account names, and lays its
program there where the node's copy is not the one this release carries (docs/people.md, 「The program on the
node」). Every call goes to `BMO_DISCORD_NODE_URL` under this unit's own key where an account service is named,
and once more under this provider's caller token, read again from `BMO_DISCORD_NODE_TOKEN_FILE` for each request,
where the node service refuses the key; the node service lets it make a run and a file transfer on a person's own
node and no other's (the node service's `docs/api.md`, 「Runs」 and 「File transfer」).

| Route | Body or query | What for |
|---|---|---|
| `GET /nodes/{nodeName}/target` | | the shell the node takes a command in, which is what says whether it is a Windows or a Linux node |
| `POST /nodes/{nodeName}/runs` | `account`, `command`, `shell`, `env` | one command: the program's folder and its checksum asked, the program readied where it was newly laid, and the program run with the call |
| `POST /nodes/{nodeName}/file` | query `account`, `path`, `total`, `checksum`; the body the program's bytes | the program laid on the node |
| `GET /nodes/{nodeName}/file` | query `account`, `path` | the run's answer read back where the node cut its output short |

The node the account names is never stood in for: a node whose resident program is not attached, or one reached
over its own login alone, answers with its own refusal and the call fails with its words.

## Calls made on the receiving side

Every hand-over goes through bmo-chat's receiver link to `BMO_DISCORD_RECEIVER_URL`, under this unit's own key
where an account service is named and `BMO_DISCORD_RECEIVER_TOKEN` otherwise (「Callers」), as the protocol states
it:

| Route | What is handed over |
|---|---|
| `PUT /rooms/{roomId}/messages/{messageId}` | a message a room said (`live`), a message already handed over and changed (`edit`), and the agent's own words read back down a socket (`live`); a line a person's own account read goes through that account (`hand_over_through`, the protocol's `accountId`) |
| `GET /accounts` | asked, not handed over: the accounts on `discord` the receiving side asks to be read, page after page, of which those on a node are read (`docs/people.md`, 「Reading」) |
| `POST /typing-marks` | a person writing in a room the receiving side listens to, as a `TypingMark` with a ten-second `lastsMs` |
| `POST /presence-changes` | whether people who stand in a room the receiving side listens to are reachable, as a `PresenceChange`, `whole` on becoming ready |

What the provider hands over:

- **A message is handed over once.** The store marks its snowflake as handed over, so a socket that reads it
  again after a reconnect finds it already handed over.
- **The agent's own words come back down the socket** like everybody else's. They are handed over under the
  agent's number in that room, and the receiving side keeps them and wakes nobody for them.
- **A file is a mark.** A picture is handed over as the picture mark and any other file as the file mark
  naming it, in the deployment's language pack (`docs/discord.md`, 「Language」); no bytes cross, and the provider declares no `fetchMedia`.
- **Room facts travel with the hand-over.** `room.identity` and `room.privateTo` carry what the
  provider already knows, so the receiving side need not ask for it.
- **The context** carries the author's handle as `senderUsername`, the words the author typed as
  `spokenText`, Discord's own payload as `metadata`, and `carriesFile` where the message carried a file.

- **A typing mark and a presence change go only where the provider declares what hears them.** The link is
  told the provider it serves, and drops a mark while `peopleTyping` is not declared and a change while
  `presence` is not (`docs/discord.md`, 「Typing and presence」).

### Needed from the receiving side

| Route | What is asked |
|---|---|
| `GET /rooms/{roomId}` | whether the receiving side listens to a room, asked before a typing mark or a presence change about it is told |

## The seam between the service and the gateway

Both processes listen on 127.0.0.1 only. Every seam route takes `BMO_DISCORD_ROUTE_TOKEN` as its bearer and
answers 401 without it. Bodies are JSON in camelCase, in the protocol's own shapes wherever the protocol has
one. A failure is answered with the protocol's error shape.

### The gateway's routes, called by the service

| Route | Body | Answer |
|---|---|---|
| `GET /health` | | `ready` (boolean), `reason` (string or null) and `version`: ready where the bot token is unset, saying so, or where Discord has accepted it; not ready, saying which, while Discord has not yet answered and once it has rejected the token (`docs/discord.md`, 「The bot token」) |
| `POST /sends` | the protocol's `ChatSendRequest`, of a kind the declaration carries, as JSON with every file inline: a file the service received as a part is read from its spool into the body, after the service has refused one larger than the dialect's `fileBytes` | 201 with `messageId` and `missed`; a refusal or a failure in the error shape |
| `GET /rooms/{roomId}` | | the protocol's `ProviderRoom`, its `modes` the voices whose account answers the room; the service keeps those its declaration has active. 404 `not-found` where the number is not this provider's |
| `GET /rooms/{roomId}/members` | | the protocol's `ChatMembers`: `members`, each `person`, `name` and `statusMessage` (`docs/discord.md`, 「The members of a room」). 404 `not-found` with the reason where the gateway holds no members of the room |
| `GET /people/{personId}/private-room` | | the protocol's `ProviderPrivateRoom`: `roomId` (number or null), the person's one-to-one with the bot account |
| `GET /hearing` | | what the bot account's socket hears beside messages: `peopleTyping` and `presence`, each `heard` (boolean) and `reason` (string or null) |
| `GET /rooms/{roomId}/channel` | query `messageId` (optional) | the person road's numbers: `channelId`, `personAccount` and `messageId` (`docs/api.md`, 「A person's account」). 404 `not-found` where the number is not one of this provider's rooms |
| `POST /people` | `users`, `numbers` | `people`, each `user` and `number`: the number of each account named, given on first sight, and the account behind each number named |
| `POST /person-rooms` | `account`, `rooms` of `channel`, `user`, `title`, `guild` | `rooms`, each `channel`, `roomId`, `privateTo` and `botReads`: a person's own one-to-ones, group conversations and guild channels numbered, or read where they stand already |
| `POST /person-sends` | `roomId`, `message`, `voice`, `account`, `prefix` | `messageId`: the number of a message that went out through a person's account, which is marked as this provider's own, with the account it went out in and the mark it went behind |
| `POST /person-heard` | `account`, `line` (one line a person's resident read: `name`, `kind`, `message`, `account`, `recipients`, `title`) | `handed`: the line numbered into its room and handed over through the account, false where it was the road's own send read back or a guild channel's the bot reads itself |

### The service's routes, called by the gateway

| Route | Body | Answer |
|---|---|---|
| `PUT /rooms/{roomId}/messages/{messageId}` | the protocol's `HandedMessage`; query `accountId` (optional), the person's account a line read through it is handed over through | the message as the receiving side holds it, 201 or 200; the receiving side's failure in the error shape |
| `POST /typing-marks` | the protocol's `TypingMark` | 204 once told, or passed over where the receiving side does not listen to the room; the receiving side's failure in the error shape |
| `POST /presence-changes` | a `PresenceInRooms`: `via`, `whole`, and `people`, each the protocol's `PersonPresence` beside `roomIds`, the rooms the person stands in | 204 once the people who stand in a room the receiving side listens to are told; the receiving side's failure in the error shape |

The service tells the receiving side a typing mark only of a room it listens to, and a presence change only of
the people who stand in one, asking it of each room named; a `whole` change is told whole even where nobody in
it stands in such a room.

The gateway offers a hand-over again, every two seconds, only while the service refuses the connection, and
keeps offering it until the service is reached; a hand-over that reached the service waits for its answer,
however long. A hand-over the service answers with a failure is not marked as handed over, so the next socket
that reads the same message offers it again. A presence change is offered again the same way, while the service
refuses the connection; a typing mark is offered once, since one offered late tells a mark that has already
ended.

## Configuration

Both processes read the same environment, which the deployment's env file supplies.

The platform's own, kept as they have always been named:

| Variable | Read by | Meaning |
|---|---|---|
| `BMO_DISCORD_TOKEN` | both | the application's bot token; the `bot-account` mode is inactive without it |
| `BMO_DISCORD_STICKERS` | gateway | the agent's stickers as `emoji:id` pairs separated by commas; a sticker asked for by an emoji not paired is refused |

Without `BMO_DISCORD_TOKEN` the provider is not configured and says so, and every mode stays down. That is a
deployment with no Discord application, not a failing one: both processes serve, and health answers ready,
naming the missing setting and the modes that are down (`docs/api.md`, 「Health」). A token that is set but that
Discord rejects is a failing deployment, and health answers not ready.

The person road, which reaches every person's own account on their own node, the same way for every person
(`docs/people.md`, 「Standing up the road」). `BMO_DISCORD_NODE_URL`, `BMO_DISCORD_NODE_TOKEN_FILE` and
`BMO_DISCORD_PEOPLE_SECRETS` stand it up or none of it does, and a deployment with none of them holds the bot
account alone; no person's account or token is part of this configuration:

| Variable | Read by | Meaning |
|---|---|---|
| `BMO_DISCORD_NODE_URL` | service | the node service's base address, which every person call is run through |
| `BMO_DISCORD_NODE_TOKEN_FILE` | service | the file this provider's caller token stands in, read again for every call on the node service |
| `BMO_DISCORD_PEOPLE_SECRETS` | service | the folder the people's own secret space stands under: one person's sign-in (a login and password, or a token) is `users/<account>/discord-sign-in` within it |
| `BMO_DISCORD_PERSON_DIR` | service | the folder the release's node programs stand in; its own `person/` beside `bin/` where unset, and a service whose running binary stands in no release's `bin/` refuses to start |
| `BMO_DISCORD_PERSON_SOCKET_URL` | service | the socket address a person's account is read on; Discord's own, `socket_url` of `policy/discord.toml`, where unset |

The person program, which the service starts on a person's node for each call, reads two variables the service sets for the run:

| Variable | Read by | Meaning |
|---|---|---|
| `BMO_DISCORD_PERSON_CALL` | person program | the call the run is handed; a run with none is refused, answering that it names no call |
| `BMO_DISCORD_PERSON_FOLDER` | person program | the account's own folder on the node, where the run's answer and the account's files stand; a run with it unset or empty is refused, answering that it names no account folder |

The caller token and the three lines are readied by the deployment itself, which also declares the caller to the
node service in its callers' folder with `personal_nodes` (`docs/people.md`, 「Standing up the road」). Until that
stands the provider attaches no person's account, and a call carrying one is refused before anything is asked.

No setting stands up the `own-account` mode: it is on an account made for the agent and declared
`unsupported` (`docs/discord.md`, 「The declaration」).

This provider's own:

| Variable | Read by | Meaning |
|---|---|---|
| `BMO_DISCORD_PORT` | both | the loopback port the service listens on; 3230 where unset, and a value that is no port number stops either process's start |
| `BMO_DISCORD_GATEWAY_PORT` | both | the loopback port the gateway listens on; 3231 where unset, and a value that is no port number stops either process's start |
| `BMO_DISCORD_ROUTE_TOKEN` | both | the token every route of the service and of the gateway takes, beside which a provider route admits a unit's key (「Callers」); required |
| `BMO_DISCORD_RECEIVER_URL` | service | the receiving side's base address; required |
| `BMO_DISCORD_RECEIVER_TOKEN` | service | the token the receiving side's routes take; required |
| `BMO_DISCORD_ACCOUNT_URL` | service | the account service's base address; none means no account service (「Callers」) |
| `BMO_DISCORD_ACCOUNT_TOKEN_FILE` | service | the file holding the account service's bearer; required with the address |
| `BMO_DISCORD_IDENTITY_FILE` | service | the file holding this unit's own key; required with the address |
| `BMO_DISCORD_LANGUAGE` | both | the language the provider's words are drawn in, as a language tag: `ko`, `en`, `ja` or `zh-CN`, matched by its language (`docs/discord.md`, 「Language」); `ko` where unset |
| `BMO_DISCORD_DATA` | gateway | the provider's own data folder, inside no checkout; it holds the number store and the avatar's learnt marks, `avatar-prefixes.txt`. Required |
| `BMO_DISCORD_SENDER_NAME` | gateway | the name the agent's own words are handed over under |
| `BMO_DISCORD_CLIENT_NAME` | both | the client name the bot account's socket identifies itself with to Discord, and the name a person's calls are made as; `bmo-discord` for a person's call where it is unset |
| `BMO_DISCORD_API_URL` | both | the REST address every call goes to; Discord's own, `https://discord.com/api/v10`, where unset. The gateway's tests and the person program's name a stand-in's here |

The two tokens this provider is given by the platform, the route bearer (`BMO_DISCORD_ROUTE_TOKEN`, the install's
token `discord.route`, `env/discord-route.token` under the data root) and the caller token
(`BMO_DISCORD_NODE_TOKEN_FILE`, the install's token `discord.node-caller`), are each `sk-bmo-` followed by 64 random
hex digits, so a secret scan finds them by their prefix; a token made without the prefix keeps working, since each is
compared whole. Each is rotated by the install's verb: `bmo install --rotate discord.route`, which carries the new
bearer into every declared file holding the old one, this provider's env file and the receiving side's road among
them, and restarts the units reading it, and
`bmo install --rotate discord.node-caller` (`docs/people.md`, 「Standing up the road」).

## Callers

The unit's own design is written as relations in `relations.toml` at the root, built into the binary: the receiver
holds `editor` on the one object `discord/chat:provider`, which every provider route is, and `act_for` on
`discord/user:*`; the file also lists, as `# no relation:` comments, the accesses that are between no two units. Where
`BMO_DISCORD_ACCOUNT_URL` names an account service:

- the key under `BMO_DISCORD_IDENTITY_FILE` (`env/identity/discord.token`, made by the `identity` deploy step) is the
  unit's own, and the service declares the relations to the account service under it at its start, asking again every
  five seconds while the service does not answer, saying a refusal once, never holding up the start;
- a provider route taking a bearer that is not the route token asks the account service whether the unit the key belongs
  to holds `viewer` (a read) or `editor` (any other call) on the object and, where `Acting-Account` names a person,
  `act_for` on `discord/user:<id>`, two checks that name no person themselves; it answers 403 where either fails, where
  the key is unknown or where the account service does not answer;
- the receiver is called with the key as its bearer, and a call it refuses 401 or 403 is made once more under
  `BMO_DISCORD_RECEIVER_TOKEN`, whose answer stands; the retry is said once, with neither credential in the line.
- the node service is called the same way, the key first and the caller token once more where the key is refused.

The seam's routes between the service and the gateway are one unit's two processes and take the route token alone.
Where no account service is named, the provider answers the route token alone and declares nothing. The `node-caller`
step writes the three account lines into the env file where they are missing, from the account service's own env file.

## Settings from an earlier release

An earlier release held one person's own Discord account on the service's machine, under `BMO_DISCORD_OWNER_ID`,
`_CHANNEL`, `_ACCOUNT`, `_TOKEN` and `_PACE_MS`. This release reads none of them, and every person's account is the
messenger account they set, on their own node. Before a release goes live, the deployment's `settle-settings`
step moves what those keys held to where any person's stands, through the account service's own routes, under the unit's key (its
address and bearer as `[settle]` in `policy/discord.toml` names them):

- the account's Discord messenger account is set to read through a node, the account service picking the node,
  where the person has set none;
- the token is written as the person's own sign-in, `discord-sign-in` in their own space, where they have set
  none, and read back from `BMO_DISCORD_PEOPLE_SECRETS`, or where the env file names none from the folder the
  `node-caller` step writes there, `secrets_folder` of `[node_caller]` in `policy/discord.toml` under the data root;
- the DM channel is written down as the person's private room in the gateway's store (`gateway/src/settle.ts`),
  as the socket writes down any person's DM once it hears a line in it;
- the keys come out of the env file, the file as it stood kept as `env/discord.env.before-settle`.

Each move is read back before the next and the env file is written last, so a move that fails leaves the file as it
stood and stops the deployment before its flip; a second run finds each move standing. An env file with none of the
keys is left as it stands, and no value is printed.

## Commands

The service's binary, `bmo-discord`, has four verbs: `node-caller --data-root <dir>` readies the person road
as a deployment's step (`docs/people.md`, 「Standing up the road」), `settle-settings --data-root <dir>` settles
what an earlier release's settings left (「Settings from an earlier release」), `serve` runs the service, and
`health` answers 0 once the
running service's own `GET /health` says ready, for the deployment's health check. Where the ready answer
carries a reason, such as a provider with no Discord application, `health` prints it on one line. It answers 1,
with the reason, where the service does not answer or answers not ready.

## The clients

`docs/openapi.json` is this repository's own API. `tools/generate.ts` generates both clients from it:

| Client | File | Calls |
|---|---|---|
| Rust | `src/seam.rs` | the gateway's routes |
| TypeScript | `gateway/src/seam.ts` | the service's hand-over, typing-mark and presence-change routes |

Neither client is edited by hand. The provider routes another unit calls are reached through bmo-chat's own
published clients, `bmo-chat` and `bmo-chat-client`; this repository writes no client of them.

## Contract gaps

Statements this provider's callers rely on that a sibling's document does not yet match, each for that sibling
to take up:

- **A person's own account is numbered by the gateway, not by the road that uses it.** bmo-chat's contract states
  no place a provider's two processes divide numbering between themselves; this repository's division is that the
  gateway holds every number (`docs/discord.md`, 「Numbering」) and the service asks it across the seam, so one
  authority numbers a provider's rooms, people and messages whichever road came to it first.
- **bmo-chat's contract says a platform whose terms forbid automating a person's account declares
  `human-avatar` `unsupported`.** Discord's terms do forbid it, and this provider declares `human-avatar` and
  `human-reader` all the same, run in each person's own account on their own node with their own sign-in, for a
  person who has chosen to run their own account here at their own risk. The contract's sentence leaves no room
  for a person who accepts that risk for their own account; until it does, this provider departs from it on that
  point alone.
- **bmo-chat publishes no TypeScript client.** Its two Rust crates serve a Rust provider, and the gateway's
  protocol pieces (`gateway/src/chat.ts`) are written here from bmo-chat's `docs/contract.md` and
  `docs/protocol.md`. Until a TypeScript package is published, a change in those shapes is matched here by
  hand.
