# A person's own account

Every person speaks on Discord in their own account, connected from their own node. The deployment's own
account is the bot's, whose socket reads every room (`docs/discord.md`, 「The socket」), and the platform
administrator's own account is the owner's road, which stands on the machine the service runs on — his node.
Every other person's account is reached through the node their messenger account names, by a program the
service carries there for each call. This document states that road; the routes and the configuration it stands
on are `docs/boundary-api.md`. Discord's terms forbid automating a user account, and what that means for an
account run here is 「Whose decision it is」.

```mermaid
flowchart LR
  R[the receiving side] -->|send, start, contacts with messengerAccount| S[the service]
  S -->|reads users/account/discord-sign-in| E[the person's secret space]
  S -->|target, runs, file| N[the node service]
  N -->|hub| P[discord-person on the person's node]
  P -->|HTTPS with the person's token| D[Discord's REST API]
  S -->|numbers, and the account it speaks through| G[the gateway]
```

## Which calls take it

- **The provider attaches people's accounts where the person road is configured** (bmo-chat's
  `docs/contract.md`, "The account a call is for"). A call that carries a person's messenger account,
  `messengerAccount`, acts in that person's account and in no other: a send of words in their voice, a listing
  of the people they can write to, and a one-to-one started for them. A call that carries none is the
  deployment's own account's, as every call was before a person set one. Where the road is not configured the
  provider attaches none, and bmo-chat refuses a call that carries one before the provider is asked.
- **A person's Discord account is reached through a node of theirs alone.** The provider declares `accountWays`
  `node`, so a person's messenger account names the node it connects from, and the console offers that way
  alone. A call that hands `own` instead, or a node account that names no node, is refused `platform` with the
  policy's `person_node`, and nothing is tried.
- **A node is never stood in for.** Every call runs on the node the messenger account names, never on another
  node of the person's and never in the bot's or the owner's account; a call that cannot run there fails saying
  why. The node service answers a run on a node whose resident program is not attached, or on a node reached
  over its own login alone, with its own refusal, which the call passes on.
- **What a person's account does:** a send of words (`text`) — in the person's own voice (`human-reader`) or
  the agent's behind its prefix (`human-avatar`) — aimed at a message where the send names one; the people they
  can write to, listed; and a one-to-one with one of them started, the one they already have where Discord names
  it. Every other send kind is refused `platform` with the policy's `person_verb`: a picture, a file, a
  sticker, a reaction, a pin, an edit and the typing state. An account that is not the application's sends
  embeds and stickers only as the application's own, and a reaction or a pin carries no mark of whose it is;
  the typing state would cost a run on the node for a mark that lapses in ten seconds. Reading a person's chats
  as they come is not done: the protocol carries a person's messenger account only on these calls, and every
  room is read on the bot account's socket.
- **Nothing of the person's account is asked before it is called on.** The road confirms an account by the call
  it is made for, and never on its own: no standing check runs for every person, since that would put a call on
  Discord, and on that person's machine, for an account that may be needed once a month.

## Whose decision it is

- **Discord's terms forbid automating a user account and can end the account for it**
  (`policy/discord.toml`, the words the `own-account` mode answers with). The owner's account runs on his own
  decision at his own risk (`docs/discord.md`, 「The owner's account」), and a person's account runs the same
  way: it stands only where that person set their own token on their own node, and it is their own account that
  a refusal or a sanction would fall on. No setting, no agent and no other person stands a road up on an
  account that is not theirs, and the provider holds no account nobody claimed.
- **The person's own words are the point.** `human-reader` through a person's road is that person typing as
  themselves on the other end; what the agent says through their account goes behind the agent's own mark, as
  it does on the owner's road.

## The program on the node

- **One program, carried by the service.** The person's side is the repository's binary `discord-person`, built
  for each system a node runs, Windows and Linux on x64, and kept in the release's `person/` folder. It is a
  handful of REST calls with no service around it: it reads nothing but the values a run hands it and Discord's
  answers, and it keeps nothing of its own.
- **Where it stands:** a folder of its own in the node's user profile, `bmo-discord` under the local application
  data on Windows and under `~/.local/share` on Linux, holding the program and one folder for each account the
  node runs calls for. Each call first asks the node, by a run, where that folder is and the SHA-256 of the
  program standing there; where it is not the one the service carries, the program is laid there through the
  node service's file transfer, so a new release is carried on its first call. Which program a node takes is
  read off the shell its target names: PowerShell is a Windows node, a POSIX shell a Linux one.
- **Each call is one run** of the program through the node service's run route, for the person's account. The
  run hands it the call in its environment as base64-encoded JSON: the act and the person's token, beside the
  REST address to call. It does the act and ends with one line of JSON on its output, base64-encoded so no
  console codepage can mangle a name, which it also writes to `answer.json` in the account's folder; an answer
  the node service cut short is read back from that file by a download. The run always ends with an answer and
  exits 0: what it could not do is in the answer.
- **One run at a time for an account,** since two writes from one account arriving together is what a platform
  reads as automation: the service holds a lock for each account while its run goes, and paces the writes
  through it.
- **Nothing stands on the node between calls.** A token is the whole credential, so there is no session file,
  no device record and no state to hold: each run is handed the token it needs, uses it and ends. The answer
  file is the only thing a run writes, and it is the account's own folder's.

## The credential

- **The sign-in is the person's own token.** The provider declares `signIn` (bmo-chat's `docs/contract.md`): the
  secret `discord-sign-in` in the person's own secret space, with the one field `token`. The console's messenger
  account screen asks it, beside the node the account connects from, and keeps it there; the service reads the
  secret for each call from `users/<account>/discord-sign-in` under the folder
  `BMO_DISCORD_PEOPLE_SECRETS` names, and hands it to the run, never writing, logging or answering a value. A
  secret that cannot be read is refused `platform` with the policy's `sign_in_unreadable`, naming the account;
  one with no token in it is refused `sign_in_missing`, naming the field. Neither asks Discord anything.
- **Discord has no sign-in a service can walk a person through.** Its API signs in no account by password or by
  a code sent to the person: the account's own token is the credential its clients use, and it is what the
  person sets. Nothing else is asked of them, and nothing is read off their machine: the service never looks at
  what a Discord client on the node holds of its own accord.
- **A token Discord refuses is that account's own affair.** Discord answers 401 or 403 to a token it will not
  take, and the call fails with the policy's `token_refused` and Discord's own words; the road holds nothing,
  because there is nothing to hold — the next call carries whatever token the person has set by then. A call
  Discord rate-limits fails with Discord's words and the seconds it asked for, and is not retried within the
  call.

## What a run does

- **Words:** `POST /channels/{channel}/messages` with the content, behind the agent's prefix where the voice is
  the avatar's, and a message reference where the send names one — `fail_if_not_exists` off, so an answer is not
  refused whole because the message it points at was taken down. Discord's answer carries the message it made: its
  id and its author id come back with the run's answer, the service hands both to the gateway, and the number the
  send is answered with is the one this provider gives that message (`docs/api.md`, 「A person's account」).
- **The people a person can write to:** `GET /users/@me/relationships` for the friends the account has, and
  `GET /users/@me/channels` for the one-to-one channels it stands in. The two are merged into one list, each
  person once, by their Discord account: named by the friend note the person gave them, else their global name,
  else their username, else the unknown-sender name in the language pack, and with the room where the account
  already has a channel with them. Nobody the account has neither a friendship nor a channel with is listed.
- **A one-to-one:** the channel the account already has with the person is taken from
  `GET /users/@me/channels`, and only where none stands is one opened by `POST /users/@me/channels` naming the
  recipient alone, with no line. Discord refuses a channel with an account the person cannot write to, and its
  own words are the answer.

## The pace of an account

- **Writes are paced per account, in the service** — the calls go from the person's node, but the service is
  what starts them: no write for an account begins sooner than `write_gap_ms` after that account's last ended,
  and no more than `writes_per_minute` of them run in a rolling minute (`people` in `policy/discord.toml`). A
  call that would break the gap waits for it under the account's lock rather than being refused. A listing and
  a start that finds the channel already open write nothing and keep no gap.
- **The provider's own calls are untouched:** the bot account's socket and the owner's account's pace stand as
  `docs/discord.md` states them, and a person's calls wait on neither.

## Numbers

- **The gateway holds every number, the person road's among them** (`docs/discord.md`, 「Numbering」). The
  service which makes the person's calls has no store of its own: it asks the gateway for the number of a
  Discord account, the account behind a number, the channel behind a room, and a room for a person's own
  one-to-one, over the seam (`docs/boundary-api.md`, 「The gateway's routes, called by the service」). One
  authority numbers a provider's rooms, people and messages, whichever road came to it first.
- **People keep the provider's numbers.** A Discord account id names the same person in every account, so a
  person a listing answers is numbered in the people space as the socket numbers everyone, and a contact's id is
  that number. A start names its other party by it.
- **A room the provider numbered keeps its number.** A channel's id is the same in every account that is in it,
  so a person's send into a room the bot's socket reads goes to that channel as the person. Discord refuses it
  where their account is not in the channel, and its words are the answer.
- **A person's one-to-one is a room of its own.** A one-to-one started for a person, or named by their listing,
  is numbered under the native id `person:<account>:<channel id>` the first time, and titled by the other
  party's name. It is a one-to-one private to that person's number, answered in the voices `human-reader` and
  `human-avatar` alone: the bot account is not in the channel, so it neither reads it nor speaks in it, and a
  send into it that carries no messenger account, or another account's, is refused `platform` with the policy's
  `person_room`. The gateway refuses its own send route for such a room the same way, whoever the voice.
- **A contact's room** is the person's one-to-one with that person where the store has numbered one for that
  account, else null.

## What comes back down the socket

- **What a person's account wrote in a room the bot reads comes back like anybody's,** under that person's
  number, in the voice the socket delivers in. It is that person's own words unless it began with a mark the
  provider has learnt — in which case it is the agent's line, handed over under the room's `identity` in the
  `human-avatar` mode with the tag left on, exactly as a line of the owner's account is (`docs/discord.md`,
  「The owner's account」).
- **The gateway is told, with each line, whose account it went out in.** The service hands the gateway the
  message Discord made, the voice it went in, the account id that message names as its author, and the mark an
  agent's line went behind: the gateway numbers the message, marks it as one this provider sent, writes the
  account down as one the road speaks through and learns the mark (`docs/api.md`, 「A person's account」). A
  line is read as the agent's only where its author is an account the provider itself sends through and it
  carries a learnt mark, so a person typing a mark of their own accord is not mistaken for the agent any more
  than a stranger is, and a person's own words are never filed as the agent's.
- **The word reaches the gateway after the line, not before it.** The socket can bring an account's first agent
  line back before the service has had the call's answer to hand on, and that one line is filed as its author's
  own words — the same moment the owner's road answers by awaiting the echo of a nonce it sent with the line,
  which the person road has none of, the call being made from another machine. The account and its mark stand
  from then on, through a restart, so it is one line of one account, once.
- **What a person's account wrote in one of its own one-to-ones comes back nowhere,** since no socket of this
  provider is in that channel; the send's own answer is what the platform holds of it.

## Standing up the road

The road stands on a provider the receiving side lists as one of its roads — that side's own configuration naming
this service's address and the bearer its routes take (`docs/boundary-api.md`, 「Configuration」) — and on the node
service, which a caller reaches only as itself and only for the nodes a person owns. Standing the road up on a
machine is four steps, in this order:

1. A caller token for this provider beside the node service's, and a table for it in the node service's
   configuration naming that token file and `personal_nodes`, so it may run a command and move a file on a
   person's own node and no other's.
2. `discord` added to the callers of every personal node whose owner is to have a road here.
3. This provider's env file given the node address, the token file and the people's secret space, and the
   service restarted.
4. Each person's messenger account set in the console: the node, and the account's token.

Where any of the first three is missing the provider attaches no person's account, and a call carrying one is
refused as bmo-chat refuses it; the bot account and the owner's road are untouched.

## Tests

The declaration tests hold `attachesPeople` with `accountWays` `node`, the `discord-sign-in` secret and its one
`token` field, and `contactList` and `startChat`, declared only where the person road's settings stand and none of
them where it does not; the two person voices active where the road stands though no owner's account has been
confirmed, and waiting on the bot token where that is missing. The people tests, against a stand-in node service
and a stand-in gateway, hold words going to the node the account names with the person's own token read for them
and nothing else handed the run, the message number and the account it went out in taken from the node's answer
and told to the gateway, an agent's line going behind its mark and telling the gateway both, a line already
behind the mark not marked twice, a reply aimed at the message the store holds and a target it does not refused,
a room of another account's own refused before the node is asked, and the refusals of an account naming no node,
a road standing on no settings, a secret unreadable, a secret naming no token, and a kind the road does not
carry; a program laid on a node that does not hold this release's and not laid again where it does; an answer cut
short read back from the account's folder; a listing numbered by the gateway with the channels that stand made
into rooms and a person Discord names none answered as the language names an unknown person; a start answered as
that account's own room, and a contact with no number answered as no contact; Discord's own refusal coming back
as the call said it, once and not again; and the deployment listing nobody and starting nothing in its own
account. The program's own tests, against a stand-in Discord, hold words going out on the bare token as the named
client, a reply aimed with `fail_if_not_exists` off, a listing merged from the account's own channels and its
friends alone — a blocked account and a friendship asked either way being no contact — a one-to-one taken where
it stands and opened with no line where none does, Discord's refusal and its rate limit answered in its own words
with the seconds it asked for, and the answer standing in the account's folder as well as printed. The pace tests
hold the gap a write waits after the account's last ended, the minute's number holding the next past its own
gap, and a minute that has passed leaving only the gap. The gateway's people tests, against a stand-in Discord,
hold a person's own one-to-one numbered once under its native id and answered as a room private to its person in
the person's voices with no identity and nothing asked of Discord, the same channel under the same account the
same room and under another account a room of its own, a title of "" leaving the one that stands, an account
never numbered given its number and a number read back to its account, an agent's line by an account the road
speaks through and a marked line it holds no record of handed over under the room's identity while the same words
by an account it does not speak through and that account's own unmarked words stay their authors', and the send
route refusing a room of that shape whoever the voice while it still sends into a room the socket reads.
