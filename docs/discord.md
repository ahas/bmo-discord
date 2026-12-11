# Discord

The Discord chat provider: one chat provider like the others, and the one with the most verbs. The deployment's
own account is the bot's; every person's own account, the platform administrator's as anyone's, is reached as
their own through a node of theirs (`docs/people.md`), and no person is set apart by a setting. It listens on a
gateway socket it opens itself and speaks over Discord's REST API, with no vendor library in between: what a
library would do here is the gateway's own hundred lines plus everything this provider does not use. The
routes, the seam and the settings are in `docs/boundary-api.md`; this document is what the provider is, how it
is set up and what it can do.

## What has to exist before anything runs

- **An application and its bot account**, made in Discord's developer portal. The bot token is what both
  sides authenticate with.
- **The MESSAGE_CONTENT intent, enabled for that application.** It is privileged: without it the gateway
  refuses the connection outright, and the bot account's socket says which intent to turn on and stands down
  rather than reconnecting for ever. An application in more than a hundred servers is reviewed before it is
  granted.
- **The bot invited into a guild**, with permission to read and send in the channels it is meant to be in.
- **For presence, the presence intent enabled for that application.** It is privileged and switched on in the
  developer portal, under the Discord account that owns the application. Without it everything else runs, and
  the provider declares no `presence` and says why (「Typing and presence」).

- **No person's account is part of the setup.** Each person connects their own account from their own node
  with their own sign-in (`docs/people.md`). Discord's terms forbid automating a user account and can end the
  account for it (`policy/discord.toml`), so each account runs on that person's own decision. No account made
  for the agent is part of the setup either.

## The declaration

| Member | Value |
|---|---|
| `key` | `discord` |
| `label` | the platform's name in the deployment's language pack (「Language」) |
| `configured` | null where `BMO_DISCORD_TOKEN` is set, else the sentence naming it |
| `can` | `text`, `replyTo`, `photo`, `document`, `sticker`, `reaction`, `pin`, `typing`, `edit` and `memberList`, as `policy/discord.toml` lists them; `peopleTyping` while the bot account's socket runs, and `presence` while it runs with the presence intent granted (「Typing and presence」); `contactList`, `roomList`, `startChat` and `album` while the person road stands, which are a person's own account's calls (`docs/people.md`, 「Which calls take it」) |
| `dialect` | `discord-markdown` (「The dialect」) |
| `shows` | null |
| `numbering` | `assigned` for rooms, people and messages, with the rooms' and people's ranges declared (「Numbering」) |
| `speakers` | false |

The modes. The bot account's stands on its token: the service reads the setting as it starts, so a token put in
place stands the mode up with the next start, and the gateway reads it each time it opens its socket or sends.
While the gateway answers that Discord has not accepted the token, the mode waits on that (「The bot token」).
The two on an account that is a person's own stand on the person road and on the bot account (`docs/people.md`):
a send in either voice goes through the messenger account it names, on that person's node, and one that names
none is refused at the call, not here, since whose account a call speaks through is the call's own.

| Voice | Reach | Standing | `canReplyTo` |
|---|---|---|---|
| `bot-account` | `all-messages` | active when `BMO_DISCORD_TOKEN` is set and the gateway does not answer that Discord has not accepted it | true |
| `human-reader` | `all-messages` | active when the person road stands and `bot-account` is active | false |
| `human-avatar` | `all-messages` | active when the person road stands and `bot-account` is active | false |
| `own-account` | `all-messages` | `unsupported` | false |

An inactive mode's reason says what it waits on: for the two person voices, the policy's `person_road` where no
road stands; then the bot token where it is missing, and what the gateway answered of the bot token where
Discord has not accepted it.

- **The bot account reads every room it is in.** It is the one account the provider holds a socket for here, and
  every message such a room says is delivered on it. A guild channel it is not in is read only through a
  person's own account (`docs/people.md`, 「Reading」).
- **`human-reader` and `human-avatar` are a person's own account, sending.** They stand on the bot account too,
  since what they say in its rooms is read back on its socket. A person's account is read by a resident on their
  node, whose one-to-one lines, own words and lines of the guild channels the bot is not in are handed over
  through that account (`docs/people.md`, 「Reading」).
- **`own-account` is `unsupported`.** It would run on an account made for the agent, which Discord's terms
  forbid automating and which nobody here has decided to risk; its reason is the terms' own words, as
  `policy/discord.toml` holds them, and no setting makes it active.
- **The bot account's rooms are not listed.** The bot account cannot ask the platform for the one-to-one channels
  it is in, and the channels a guild answers with include those the bot cannot read, so no list the platform
  gives is the rooms the account is in. `roomList` is a person's own account's listing, read off their resident
  (`docs/people.md`, 「Reading」), and the deployment's own account lists none.
- **The members of a room are listed** (`memberList`), as the bot account can tell them without a privileged
  intent (「The members of a room」).

## The socket

- **One gateway connection, the bot account's, kept open**: the hello names the beat, the socket heartbeats on
  it, and a dropped socket is opened again with growing delay.
- **A session is resumed where the platform lets it** and started fresh where it does not, so a blip does not
  deliver a room's messages twice or lose them. It is resumed only at the address the session's ready named; a
  ready naming none keeps no session to resume.
- **A refused intent is not a blip.** The close code that says a privileged intent is not enabled, met while
  the identify asked for presence, takes the presence intent away and opens the socket again without it; met
  without it, the code stops the bot account's socket, with one line naming MESSAGE_CONTENT, instead of
  reconnecting for ever.
- **A rejected token is not a blip either.** The close code that says authentication failed stops the bot
  account's socket, with one line saying Discord rejected `BMO_DISCORD_TOKEN`, and the gateway holds the token
  as rejected (「The bot token」).
- **The socket runs** from the session's ready, or its resume, until it closes.
- **Every request of the bot account carries its token under the `Bot ` scheme**, and the identify names the
  intents the provider reads with: the guilds, guild and direct messages, MESSAGE_CONTENT, guild and direct
  message typing, and the guilds' presences while that intent is granted.
- **The bot account's own id is read off the token's first segment**, so the provider knows who it is in a
  room before the socket is open.
- **The socket identifies itself** with the client name `BMO_DISCORD_CLIENT_NAME` gives.
- **Guild channels and one-to-one DMs are this provider's rooms.** A bot account is never in a group DM.

## The bot token

Whether Discord accepts `BMO_DISCORD_TOKEN` is the gateway's to find out, and health and the bot account's mode
stand on it (`docs/api.md`, 「Health」).

- **Without the token nothing is asked.** The provider is not configured: the gateway answers ready and says the
  token is not set, and every mode is down.
- **The gateway asks Discord as it starts**, through the bot account: the current-user call, `GET /users/@me`.
  Discord answering with the account accepts the token; Discord refusing it as unauthorized or forbidden rejects
  it; a check that does not reach Discord, or meets any other failure, leaves it not yet answered.
- **The socket answers it too.** A session's ready accepts the token, and the close code that says
  authentication failed rejects it and stops the socket (「The socket」). So a token the first check could not
  ask about is accepted once the socket's session is ready.
- **The answer stands until Discord gives another.** An accepted token stays accepted through a dropped socket;
  a rejected one stays rejected until the gateway starts again, a new token with it.
- **While the token is not yet accepted, or rejected,** the gateway answers not ready saying which, and the
  service's health and the `bot-account` mode say the same.

## Which account answers a room

- **The bot account answers every room.** A send that names no voice speaks in it.
- **What the provider has heard in a room is written down per room.** The voice of the socket that heard the
  room last is written over whatever stood. A voice the store holds that is not `bot-account`, such as
  `own-account`, counts as none, and the room is answered by the bot account.
- **A line the bot account's socket hears** that no person's account sent is handed over in the voice of the
  account that heard it.
- **A send speaks with the voice it names**, or with the voice the room is answered by. `human-reader` and
  `human-avatar` go through the messenger account the send names, on that person's node (「A person's voices」);
  the gateway's own send route speaks as the bot account alone and refuses any other voice. `own-account` is
  refused with the terms' words.
- **A room's `modes`** are `bot-account` in a room the bot account reads, and `human-reader` and `human-avatar`
  in a person's own one-to-one (`docs/people.md`, 「Numbers」), each only while the declaration has it active.

## A person's voices

Every person's own account sends the same way, through the person road from that person's node
(`docs/people.md`); the provider holds no person's token, and no account answers for another.

- **`human-avatar` carries the send's own prefix.** The receiver hands every agent send the speaking agent's name
  tag as its `prefix`, and the words go out behind it, followed by one space unless it ends in one. A send in
  that voice whose `prefix` is missing or blank is refused, so no account says the agent's words unmarked. Words
  that already begin with the prefix's mark, the prefix with its trailing whitespace trimmed, are not doubled.
- **`human-reader` carries the person's own words** exactly as given.
- **Every prefix is learnt.** The gateway keeps its mark, written one a line to `avatar-prefixes.txt` in the
  provider's data folder, so a tag is recognised after a restart too.
- **A line of the avatar's is the agent's wherever the socket brings it.** A line from an account the road
  speaks through that went out in `human-avatar`, or whose typed words begin with a learnt mark, is handed over
  under the room's `identity` in the `human-avatar` mode with the tag left on (`docs/people.md`, 「What comes
  back down the socket」).

## What a Discord room can do

- **The verbs:** text, an answer aimed at a message, a picture, a file, a sticker, a reaction, a pin, the
  typing state, and an edit of what the agent itself said. It is the fullest surface of the providers.
- **A call to Discord's REST API waits for its answer,** however long Discord takes: it ends on the answer or
  on a connection that breaks, and TCP keep-alive on the socket tells a Discord that has gone from one still
  answering.
- **A reaction is the agent's own.** A bot may add and remove only its own, which is what the provider does.
- **A sticker is named by an emoji.** Discord names a sticker by an id of its own, so `BMO_DISCORD_STICKERS`
  pairs each emoji with the application's sticker id, and a sticker asked for by an emoji the pairing does not
  hold is refused, naming the emoji.

## The members of a room

A room's members are the people the bot account can tell are in it, each once, under the number this provider
gives them, the sender number their messages carry. The provider never asks for a guild's whole member list:
that call needs the privileged server members intent, which this provider does not ask for.

- **A DM is its recipient and the bot account.** The gateway asks Discord for the channel
  (`GET /channels/{channel}`) and lists the recipient it names, then the bot account as the current-user call
  (`GET /users/@me`) names it.
- **A guild channel is everyone the provider has seen write in it, each confirmed.** The bot account comes
  first, then every person heard writing in the channel in the order the provider first heard them, each asked
  of Discord one at a time (`GET /guilds/{guild}/members/{user}`, which needs no privileged intent). A person
  Discord answers is not a member of the guild, or not an account at all, is left out, so one who left or was
  removed drops from the list. Discord's answer says who is in the guild, not who can still read the channel,
  so a member whose permissions no longer let them read it stands until they leave the guild.
- **The store keeps each room's writers** as the socket delivers their messages, the agent's among them; a
  deletion adds nobody.
- **A person is named as the room calls them:** their nickname in the guild, else their display name, else
  their username, else the unknown-sender name in the language pack. No status line is given.
- **A person stands with no number** where this provider has never numbered them: it gives no number only to
  list somebody.
- **A room whose members are not held is answered `not-found`** with the reason: a number that is not one of
  this provider's rooms, a channel that is neither a DM nor a guild's, and a call Discord answers with any other
  failure, its own words included, so a refused or rate-limited call never shortens the list in silence.

## The dialect

`discord-markdown`, run by the service:

- **Limits:** 2,000 characters a message and a caption, ten embeds on one message, and 25 MB a file on a guild
  with no boost. Nitro and boosts raise them, and nothing here counts on that.
- **Discord reads markdown itself**, so the marks go out as they were written and nothing is converted or
  escaped: the markup is the text, the plain text is the text, and it never says it is formatted beyond that.
- **Nothing is folded here**, so a room of this dialect asks for no fold decision, and a long answer goes out
  as consecutive messages, cut at its own markdown's seams.
- **It never faults**, and a reader sees the markup as it stands.
- **What a writer is told** is the `writing` sentence in `policy/discord.toml`.

## Typing and presence

What bmo-chat's `docs/presence.md` asks of a chat service, as the bot account's socket hears it. Each is told
to the service across the seam, and the service tells the receiving side of it only for a room the receiving
side listens to (`docs/boundary-api.md`, 「Calls made on the receiving side」).

```mermaid
flowchart TD
  D["Discord: typing start, presence update, guild"] --> G["the gateway: numbers, rooms"]
  G -->|seam: typing marks, presence in rooms| S["the service"]
  S -->|asks each room| R["the receiving side"]
  S -->|marks and presence of listened rooms| R
```

### Typing

- **Heard on the bot account's socket** through the two typing intents, guild message typing and direct
  message typing, which are not privileged.
- **Each typing start is a mark `on`** with a life of `typing_lasts_ms` in `policy/discord.toml`, ten seconds,
  as Discord gives one. Discord tells no stop, so a mark ends by its life or by the person's message.
- **Only in a room the provider has numbered,** since a channel no message has come from is no room the
  receiving side holds, and the service tells the mark only where the receiving side listens to the room.
- **The account the provider reads by is never told of.** A typing start of the bot account is passed over.
- **`peopleTyping` is declared while the bot account's socket runs.**

### Presence

- **Heard as the guild members' presence updates,** which need the privileged presence intent.
- **Discord's states are mapped:** online is `online`, idle is `away`, do not disturb is `online`, and offline
  is `offline`. Discord names no moment last seen, so `lastSeenAt` is null.
- **Whether the intent is granted is read from the application.** As the gateway starts and every
  `presence_check_ms` in `policy/discord.toml` after, it asks Discord for the application the bot token is
  (`GET /applications/@me`) and reads its flags: the intent is granted where they carry the presence intent,
  full or limited. The identify asks for presence only while it is granted. A check that finds it newly granted
  opens the socket again so the next identify asks for it, and a connection Discord refuses for an intent while
  presence was asked for takes it away until the next check.
- **Until it is granted, the provider says so:** the gateway's answer about what it hears carries the reason,
  and both processes write one line naming the presence intent and where it is switched on.
- **`presence` is declared while the socket runs with the intent granted.**
- **A person is told of in the rooms they stand in:** a member of a guild in every channel of that guild the
  provider has numbered, and the one person of a DM in that DM. The service tells only the people who stand in
  a room the receiving side listens to, and never the bot account.
- **A whole list on becoming ready.** After a fresh session's ready Discord sends every guild the ready names,
  with its members and their presences. Once every one has come, or `presence_gather_ms` after the ready, the
  gateway tells every person it holds a presence of as a `whole` list; a member a guild lists with no presence is
  `offline`. A guild that comes later, and every presence update, is told as a change of the people it names.
- **What it holds is kept in memory alone**, and a new session starts it again from its ready.

## Numbering

- **Rooms, people and messages are all numbered by this provider.** A Discord id is a snowflake, a 64-bit
  number written as a string and larger than a JSON number holds exactly, so the platform's ids stay strings
  and the provider's own numbers are what every hand-over and every send carries.
- **The gateway keeps the numbers** in its store, `discord.sqlite` under `BMO_DISCORD_DATA`: a number for each
  channel, each person and each message it has seen or sent, the messages it has handed over, the voice each
  room is answered by, the one person of each DM channel, the guild of each guild channel, every person heard
  writing in each room, and the person road's rooms, accounts and sends (`docs/people.md`, 「Numbers」). Beside
  it, `avatar-prefixes.txt` holds the avatar's learnt marks, one a line (「A person's voices」).
- **The ranges:** room numbers count down from −8,000,000,000,000 and person numbers count up from
  8,000,000,000,000, each taking one past the furthest the counter has ever reached, so a number once given is
  never given again. A message number counts up from one within its room, past the highest the room was ever
  given.
- **The declaration carries the ranges** (`policy/discord.toml`): rooms from −8,999,999,999,999 to
  −8,000,000,000,000 and people from 8,000,000,000,000 to 8,999,999,999,999, both ends included. They stand
  clear of KakaoTalk's (rooms below −9,000,000,000,000, people above 9,000,000,000,000) and of Telegram's
  native numbers, and the receiving side refuses a numbering whose ranges overlap another provider's.
- **A message is handed over once.** The store marks a message as handed over as it goes to the service, so a
  socket reading it again, after a reconnect, finds it there; a hand-over that fails takes the mark off again.
- **A DM channel is a one-to-one with the agent.** A message with no guild sends the gateway to ask the
  platform for the channel, once a run for each such channel, and a channel whose type is a DM writes down
  its recipient as the person it is with, which is that person's private room (`docs/api.md`, 「Private
  rooms」). A guild channel is nobody's. Every person's DM is found this one way.
- **A room, a person and a message are numbered in one place, whichever road came to it first.** The gateway's
  store gives the numbers, and the road that reaches a person's own account asks it for them across the seam: the
  channel behind a room, the number of a Discord account and the account behind a number, a room for a person's
  own one-to-one, and the number of a line that went out through one (`docs/people.md`, 「Numbers」). A person's
  one-to-one is numbered under the native id `person:<account>:<channel id>`, which is the shape that keeps it
  from ever being taken for a channel the bot account stands in.

## What a message carries

- **A file is a mark in the record.** A picture is handed over as the picture mark, and any other file as the
  file mark naming it, both from the language pack. The provider declares no `fetchMedia`: a file somebody posted
  cannot be asked for back.
- **An author Discord gives no name for** is handed over under the unknown-sender name in the language pack,
  and an attachment Discord gives no file name for is named by the unnamed-file word there.
- **A message's origin says what happened.** A message a room said is handed over `live`, and one already
  handed over whose words or sender changed is handed over `edit`, so the receiving side replaces it with the
  sender the edit carries. A message taken back leaves the record as it was: a deletion is handed over to
  nobody.
- **Times are epoch milliseconds**, as the protocol states them, and rooms, people and messages cross as the
  provider's signed 64-bit numbers.

## Language

The words a person reads that this provider draws stand in its language packs under `lang/`, one file per
language: Korean (`ko`), English (`en`), Japanese (`ja`) and Simplified Chinese (`zh-CN`). Each pack holds the
same words with the same marks: the platform's label, the picture mark, the file mark naming the file, the
unknown-sender name and the unnamed-file word. The label is the platform's own name, Discord, in every pack
but the Korean one.

A deployment speaks one language, the one `BMO_DISCORD_LANGUAGE` names (`docs/boundary-api.md`,
「Configuration」), and both processes read it the same way: a tag names its pack by its language, so `ja-JP`
is `ja` and any Chinese tag is `zh-CN`, and a deployment that names none, or one no pack is shipped for, speaks
Korean. Every pack is built into the service and the gateway, so the setting needs no file in place.

## Refusals

Every refusal is a bmo-chat refusal code with its English sentence, answered with that code's status:

| Where | Code | Detail |
|---|---|---|
| no token is set: a send in the `bot-account` voice, or naming no voice and no account | `account-unavailable` | the policy's `bot_unconfigured` |
| no token is set: any other send | `not-ready` | |
| a room this provider has not numbered | `platform` | "There is no room {room}." |
| a voice the gateway holds no account for: a person's voice, or one Discord has no account for | `platform` | "That account cannot send: {why}." |
| a send in a person's voice that names no messenger account | `account-unavailable` | the policy's `messenger_unnamed` |
| a `typing` send for an account the send names (`accountId`) | `platform` | "This provider shows typing only in the bot account, not for account {account}." |
| a `human-avatar` send with no prefix, or a blank one | `platform` | "A human-avatar send needs a prefix, and this send names none." |
| an edit, a reaction or a pin of a message this provider has not numbered | `platform` | "There is no message {message}." |
| a sticker the pairing does not hold | `platform` | "No sticker is paired with {emoji}." |
| a document larger than the dialect's `fileBytes` | `platform` | "The file {name} is {size} bytes, and Discord takes at most {limit}." |
| an album in the deployment's own account | `platform` | the policy's `bot_album` |
| a send the declaration does not carry | `unsupported-capability` | |
| a call carrying a person's messenger account | as `docs/people.md` states them | the road's own sentences, from `policy/discord.toml` |

With no token set the provider is not configured, yet its health is ready, so the service answers what the
base would otherwise turn away as not ready itself, without asking the gateway: a send in the bot account's voice
is refused saying the bot account is not configured, any other send is refused `not-ready`, a room is none this
provider owns, a room's members are not held, and a person has no private room.

## Tests

The person road's own tests are `docs/people.md`, 「Tests」. The service's tests, against a stand-in gateway, hold
its health, the declaration's modes and capabilities (the two person voices standing on the person road alone),
a room's members and modes, what its socket hears, and a document sent inline or refused by its size. The
gateway's tests, against a stand-in Discord, hold the bot token's standing, typing and presence (a typing send in
a person's voice or for another account refused), a room's members, a person's private room found the same way
for everyone, and the person road's numbers and lines. The language test, in both processes, holds every pack
holding the same words. No Discord test account is connected, so the rest of the behaviour tests are deferred.
