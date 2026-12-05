# The Discord provider's fixed API

**Fixed at the release the commit is tagged with.**

This document is `bmo-discord`'s fixed API, in the common wire format, grouped by the resource each route
acts on. `docs/openapi.json` is the same contract in machine form, and the two clients beside the code —
`src/seam.rs` and `gateway/src/seam.ts` — are generated from that one document by `tools/generate.ts`. Where
this document and the OpenAPI document disagree, the OpenAPI document stands.

The wire format, the shape of routes and bodies, the error codes and the rules between units are bmo-chat's
(`docs/conventions.md`). The provider routes another unit calls are bmo-chat's too, and this document does
not restate them: they are `docs/protocol.md` and `docs/openapi/provider.json` in that repository, served
here exactly as they state them.

## What the provider serves

- **The chat protocol's provider routes**, all of them, as bmo-chat's `provider_router` serves them: the
  declaration, health, sends, the rooms of the account, a room, a person's private room, a message's files, the dialect
  readings and checks, and the avatar routes. This repository adds no public route beside them.
- **Its own loopback API**, the seam between its two processes, stated below. It is not a route another unit
  calls; both processes listen on `127.0.0.1` only and every route takes `BMO_DISCORD_ROUTE_TOKEN` as its
  bearer, answering 401 without it.

The provider declares `text`, `replyTo`, `photo`, `document`, `sticker`, `reaction`, `pin`, `typing`, `edit` and
`memberList`;
`peopleTyping` while the bot account's socket runs, and `presence` while it runs with the presence intent
granted (`docs/discord.md`, 「Typing and presence」); and `contactList`, `roomList`, `startChat` and `album`
while the person road stands, since a person's own account is the only one this provider lists contacts or
rooms for, starts a conversation in or sends several pictures in one message through (`docs/people.md`, 「Which
calls take it」). It declares no `fetchMedia`, no `avatars`, no `history` and no audio, voice or delete send,
and no album without the road, so the base refuses those before this provider is asked.

Its `bot-account` mode is active where the bot token is set and the gateway does not answer that Discord has
not accepted it, and its `human-reader` and `human-avatar` modes — the owner's account sending, and every
person's own account the road reaches — while the bot account's is and either the gateway has confirmed the
owner's account with its own call or the person road stands; each is inactive otherwise, saying what it waits on. Its `own-account` mode is declared `unsupported`, with Discord's
terms as the reason (`docs/discord.md`, 「The declaration」).

## The wire

- **Keys** are camelCase. **Times** are integers of epoch milliseconds. **Rooms, messages, senders and every
  other id** are signed 64-bit integers.
- **A list is a page**, `{"items": [...], "more": boolean}`.
- **A failure is a non-2xx status** whose body is `{"code": ..., "error": ...}`. A refusal is answered by
  status too; no success carries a refusal flag.

### Codes

| Status | `code` | When |
|---|---|---|
| 400 | `bad-request` | the body or the query is not the shape the route takes |
| 401 | `unauthorized` | the token is missing or wrong |
| 404 | `no-route` | no route answers this method and path |
| 404 | `not-found` | the number names no room this provider owns |
| 422 | `platform` | Discord refused, for this provider's English reason |
| 422 | `unsupported-capability` | the send's kind is not one the provider declares |
| 500 | `failed` | the process failed while answering |
| 503 | `not-ready` | the provider is up and cannot answer yet; `Retry-After` says when to ask again |

A send this provider does not perform is a refusal; its code is one of the refusal codes `bmo-chat`'s
`docs/contract.md` lists, answered with that code's status.

## Health

| Route | Answers |
|---|---|
| `GET /health` | `ready` (boolean), `reason` (why not while not ready; while ready, what is down, or null) and `version` (the service's own version) |

Health says whether the provider's processes serve, not whether a Discord application stands behind them:

- **Ready** once the gateway answers that it is ready.
- **Ready with no Discord application.** Where `BMO_DISCORD_TOKEN` is not set the provider is not configured,
  and that is a mode down, not a process failing: the answer is ready, its `reason` names the missing setting
  and every mode that is down. Every mode then stands inactive, and a send, a room or a private room is answered as
  an unconfigured provider answers it (`docs/discord.md`, 「Refusals」).
- **Not ready** while the gateway does not answer, while Discord has not yet answered whether it accepts the
  bot token, and once Discord has rejected it; the `reason` says which.

## The owner's account

| Route | Answers |
|---|---|
| `GET /owner-account` | `ready` (true once the gateway has confirmed the owner's account with Discord), `reason` (why not, null when confirmed) and `version` |

The gateway answers from its last confirmation and makes no call on Discord to answer it; how it confirms the
account is `docs/discord.md`, 「The owner's account」.

## What the socket hears

| Route | Answers |
|---|---|
| `GET /hearing` | `peopleTyping` and `presence`, each `heard` (boolean) and `reason` (why not, null while heard) |

`peopleTyping` is heard while the bot account's socket runs, and `presence` while it runs with the presence
intent granted. The gateway answers from what it holds and makes no call on Discord to answer it.

## Rooms

| Route | Query | Answers |
|---|---|---|
| `GET /rooms/{roomId}` | | one room: `id`, `owns`, `identity`, `privateTo`, `title`. 404 `not-found` where the number is not this provider's |
| `GET /rooms/{roomId}/members` | | `members`, the room's members as bmo-chat's `docs/contract.md` states them, each `person` (number or null), `name` and `statusMessage` (always null). 404 `not-found` with the reason where the members are not held |

`identity` is the sender number the account's own words carry in the room, and `privateTo` is the one person of
a one-to-one, null for a room of several; it alone marks a person's private chat, the channel
`BMO_DISCORD_OWNER_CHANNEL` names being private to the owner before a line in it is heard. `modes` are the voices whose account answers the room: `bot-account`
in every room, and `human-reader` and `human-avatar` besides where the owner's account answers it
(`docs/discord.md`, 「The owner's account」). The service answers the protocol's room with those of them its
declaration has active, and with every active voice where the gateway names none. With no bot token set the
service owns no room and answers 404 `not-found` without asking the gateway.

A room's members are what the bot account can tell without a privileged intent: a DM's recipient and the bot
account, and a guild channel's bot account and every person heard writing in it whom Discord confirms is still a
member of the guild (`docs/discord.md`, 「The members of a room」). The service answers the protocol's
`GET /rooms/{roomId}/members` with the gateway's list as it stands, and with the gateway's `not-found` reason as
its own; with no bot token set it holds no members and does not ask the gateway.

## Private rooms

| Route | Answers |
|---|---|
| `GET /people/{personId}/private-room` | `roomId`, the person's one-to-one with the bot account, or null |

The room is the channel `BMO_DISCORD_OWNER_CHANNEL` names for the owner's number, else a DM of the bot account
the store has written down as the person's, the first numbered where there are several. The gateway answers from
what it holds: the bot account opens no conversation as itself, so a person it holds no DM with has none.

## Sends

| Route | Body | Answers |
|---|---|---|
| `POST /sends` | a send as bmo-chat's `docs/contract.md` states it: `roomId`, `kind`, the kind's `fields`, and optional `mode`, `speaker`, `tag`, `prefix` and `replyToMessageId` | 201 with `messageId` (null where Discord gives none back) and `missed`, the pictures of an album sent through a person's account that did not come, empty for every other send |
| | | A send that does not go is answered with the refusal's code and status |

A `typing` send that names an `accountId` is refused `platform`: a person's typing goes only in their own
voice, and this provider types only as the bot account and the owner's account.

The provider attaches a person's own messenger account (`messengerAccount`, bmo-chat's `docs/contract.md`,
"The account a call is for") where the person road stands, and then a send, a start or a listing that carries one
acts in that person's own account on the node it names (`docs/people.md`, 「Which calls take it」). Where the road
does not stand the provider attaches none, and bmo-chat refuses such a call before the provider is asked; a call
that carries no messenger account is the deployment's own account's, as every call is.

A send that carries a person's messenger account is `text`, `photo`, `album` or `document`, in `human-reader`
or `human-avatar`, its files attached to one message; every other kind is refused `platform` with the road's
`person_verb`. Its `replyToMessageId` is aimed the way the owner's account's is, and a target the store holds
no number for is refused. What went out is answered with the
number this provider gives the message, and the account it went out in is written down at the gateway, so the
line read back down the bot account's socket is known (`docs/people.md`, 「What comes back down the socket」). A
send into a room that is another person's own one-to-one is refused `platform`; so is a send into such a room
that carries no messenger account, whoever the voice it names.

A send whose `mode` names `human-reader` or `human-avatar` and that carries no messenger account goes out through
the owner's account only where no person road stands and it names the owner's account, `BMO_DISCORD_OWNER_ACCOUNT`; any other
is refused `account-unavailable` (`docs/people.md`, 「Which calls take it」). It goes out at the
provider's pace, in a room that account answers, and only as `text`, `edit` or `typing`. `prefix` belongs to the
`human-avatar` voice: its words go out behind it, and a send in that voice whose `prefix` is missing or blank is
refused, since the provider holds no prefix of its own. In every other voice `prefix` puts nothing before the
words, so a `human-reader` send carries the owner's words as given. Every prefix a `human-avatar` send carries is learnt,
and a line from the owner's account beginning with a learnt mark is handed over as the agent's, under the room's
`identity` in the `human-avatar` mode with the tag left on (`docs/discord.md`, 「The owner's account」). A send
whose `mode` names `own-account`, or a voice whose account is not held, is refused `platform`.

A document's `bytes` come inline, as base64, or, in a multipart send, as a part (bmo-chat's `docs/protocol.md`,
「Files carried as parts」). A document larger than the dialect's `fileBytes`, 25 MiB, is refused `platform`
before its bytes are read.

## A person's account

The person road's calls. Every one of them is the service asking the gateway for a number it holds, since the
gateway is what numbers this provider's rooms, people and messages (`docs/discord.md`, 「Numbering」); none of
them asks Discord anything.

| Route | Body or query | Answers |
|---|---|---|
| `GET /rooms/{roomId}/channel` | query `messageId` (optional) | `channelId` (the channel the number stands for), `personAccount` (whose own one-to-one it is, null where it is a room the socket reads) and `messageId` (the platform's own id of the message number the query names, null where the store holds none). 404 `not-found` where the number is not one of this provider's rooms |
| `POST /people` | `users` (the Discord accounts to number) and `numbers` (the numbers to read back to accounts), either list empty | `people`, each `user` and `number`, one pair for every account named and every number named; an account never numbered before is given its number now |
| `POST /person-rooms` | `account` and `rooms`, each `channel`, `user`, `title` and `guild` (the guild of a guild channel, whose `user` is empty; absent for a one-to-one and for a group conversation, whose `user` is empty too) | `rooms`, each `channel`, `roomId`, `privateTo` (the person the one-to-one is private to, null where the account names none this provider knows, and for a group conversation or a guild channel) and `botReads` (whether the bot account reads a guild channel itself) |
| `POST /person-sends` | `roomId`, `message` (the id Discord made, null where it gave none), `voice`, `account` (the Discord account it went out in) and `prefix` (the mark an agent's line went behind, null in the person's own voice) | `messageId`, the number this provider gives that message, null where Discord gave it none |
| `POST /person-heard` | `account` and `line`, one line the person's resident read off Discord's socket: `name`, `kind` (`created` or `edited`), `message` (Discord's message object), `account` (the Discord account the resident reads as), `recipients` and `title` (a guild channel's name) | `handed`: true where the line was numbered into its room and handed over through `account`, false where it was a line the road itself sent, read back, or a guild channel's the bot account reads itself |

- **`personAccount` is read from the room's native id**, which is `person:<account>:<channel>` for a person's own
  one-to-one or group conversation and a bare channel id for every other room; the channel `channelId` answers with is the channel
  itself either way, so the road never reads an id of this repository's making.
- **A person's own one-to-one is a room of its own**: one-to-one, private to the person its other party is
  numbered as (a group conversation is the same but private to nobody), answered in `human-reader` and `human-avatar` alone, with no identity — the bot account is not in
  the channel, so it neither reads it nor speaks in it (`docs/people.md`, 「Numbers」). `GET /rooms/{roomId}`
  answers such a room the same way, and `POST /sends` refuses it whoever the voice.
- **A guild channel read through people's accounts alone** keeps its bare channel id, and is answered the same
  way while the bot account has not read it: no identity, the person's voices alone, `POST /sends` refused
  (`docs/people.md`, 「Reading」).
- **`POST /person-rooms` numbers or reads, and never both twice**: the room a channel already has is answered
  with the number it holds, its title written over where one is newly named.
- **`POST /person-sends` marks the message as one this provider sent** — the same mark a send through the owner's
  account leaves — and where a `prefix` comes it is learnt, and the account written down as one the road speaks
  through, which is what lets a line of the agent's be known as the agent's read back down the socket.

## Messages

| Route | Body | Answers |
|---|---|---|
| `PUT /rooms/{roomId}/messages/{messageId}` | a message as bmo-chat's `docs/contract.md` states it, with `origin`, `senderId`, `senderName`, `sentAt`, `text`, `replyToMessageId`, `via`, `album`, `mode`, `context`, `room`, `files` and `gathering`; query `accountId` (optional), the person's account a line read through it is handed over through | 201 where the receiving side did not hold the message before, 200 where it did, with the message as held |

A message the receiving side could not take is answered with its own error shape and status, so `not-ready`
reaches the hand-over as it came. A hand-over is offered again only while nothing listens at the receiving
side, every two seconds until something does; a request that reached a listener waits for its answer and is
never offered again.

The provider hands over `live` and `edit` messages under their room and number; it declares no `history`, so
no past message is read back. A message that carried a file crosses as a mark in `text` with
`context.carriesFile`; no bytes cross, since the provider declares no `fetchMedia`.

## Typing and presence

| Route | Body | Answers |
|---|---|---|
| `POST /typing-marks` | a typing mark as bmo-chat's `docs/contract.md` states it: `via`, `roomId`, `personId`, `on` and `lastsMs` | 204, told where the receiving side listens to the room and passed over where it does not |
| `POST /presence-changes` | `via`, `whole`, and `people`, each `personId`, `state`, `lastSeenAt` and `roomIds`, the rooms the person stands in | 204, the people who stand in a room the receiving side listens to told as a presence change |

A failure of the receiving side is answered with its own error shape and status. The gateway offers a presence
change again while nothing listens at the service, every two seconds, and a typing mark once.
