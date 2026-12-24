# Hyperbox

A local-first desktop email client for Linux, macOS and Windows that brings many mail Accounts into one calm, fast interface. Write "Hyperbox" in sentences and lowercase `hyperbox` only in the logo.

## Language

### Mailboxes and screens

**Account**:
One connection to a mail provider (e.g. a Gmail address or an IMAP login) that owns its own mail.
_Avoid_: Mailbox, profile, inbox

**Unified Inbox**:
The built-in View that merges the inbox of every Account into one list, newest first.
_Avoid_: All inboxes, combined inbox, multi-inbox

**View**:
A saved query rendered as one list of mail, which may span Accounts (e.g. "Starred", "From boss").
_Avoid_: Smart folder, filter, split, section

**Board**:
A user-arranged screen of several Views laid out as dockable panes.
_Avoid_: Multi-inbox, multiple inboxes, dashboard

### Organizing mail

**Message**:
One email within one Account, identified by its Message-ID; server-side copies of it in that Account are the same Message.
_Avoid_: Email, mail item, copy

**Automated Message**:
A Message sent by a machine (receipts, notifications, mailing lists) rather than written by a person; shown dimmed so people stand out.
_Avoid_: Bulk, noise, newsletter, promotional

**Thread**:
A conversation of related Messages within one Account; the default row in a mail list.
_Avoid_: Conversation, chain

**Folder**:
A named collection of Messages within one Account; a Message may sit in several Folders at once (a Gmail label is a Folder).
_Avoid_: Label, tag, mailbox, category

A Thread appears in a Folder when any of its Messages is in that Folder.

### Sending

**Draft**:
A Message being written that has not been handed to the Outbox.
_Avoid_: Compose, unsent message

**Outbox**:
The local queue of Messages waiting to leave Hyperbox; holds them while offline, during the undo window, or until a scheduled send time.
_Avoid_: Queue, pending, send queue

**Scheduled**:
The Outbox Messages that wait for a send time to come (Send later); the sidebar lists them apart from the Outbox. Hyperbox sends one at its time while it runs, or when it opens after that time.
_Avoid_: Snoozed, delayed, later

**Reminder**:
"Remind me if no reply" on a sent Message: when no one but the person writes in its Thread by the time, the Thread shows on top of the Inbox with "No reply yet" (not unread) until it is archived, trashed or answered. A reply from someone else ends it without a word. "Cancel if someone replies" is its pair for a Scheduled reply: a reply from someone else first takes it back to the Drafts.
_Avoid_: Follow-up, nudge, snooze

**Identity**:
An address an Account sends from: its own address, or an alias the provider lets it use; each has the name people see and its own Signature. A reply is from the Identity the original was sent to.
_Avoid_: Persona, send-as (Gmail's word)

**Signature**:
The text Hyperbox adds at the end of a Draft for its Identity; it follows a change of From until the person edits it.
_Avoid_: Footer, sign-off

**Signature design**:
How a Signature looks: one of Hyperbox's three designs (plain, logo beside, logo above), a design AI wrote with its fields marked, or the person's own HTML (docs/adr/0025).
_Avoid_: Template, layout, theme

**Image host**:
Hyperbox's public store for the images of a Signature (the logo and the link icons) at `r2.hyperbox.email`, so every mail program can show them; an image's address is the hash of its bytes.
_Avoid_: CDN, upload server, image proxy

**Snippet**:
Text the person saves under a name (Settings › Compose › Snippets) and puts in a Draft with ";" or Ctrl ;. Variables in braces (`{first_name}`) take the Draft's values; one with no value stays visible, and the checks before a send ask about it.
_Avoid_: Template, canned response

**Archive** (verb):
Taking a Thread out of the Inbox without deleting it; a later reply brings it back.
_Avoid_: Done, file away

### Calendar

**Calendar**:
A named collection of Events that one Account owns (e.g. "Work", "Birthdays"); an Account can have several. Its color is a shade of the Account's color.
_Avoid_: Agenda, schedule

**Unified Calendar**:
The built-in screen that shows the Events of every Calendar of every Account on one time grid.
_Avoid_: All calendars, combined calendar

**Event**:
One entry in one Calendar with a start and an end, or a whole day; a recurring Event is one Event with a rule, and its single dates are Occurrences.
_Avoid_: Appointment, meeting, entry

**Occurrence**:
One date of a recurring Event; changing one Occurrence makes an exception of that Event, not a new Event.
_Avoid_: Instance, repeat

**Attendee**:
A person invited to an Event, with an answer: accepted, maybe, declined or no answer.
_Avoid_: Guest, participant, invitee

**Invitation**:
A Message that carries an Event for its recipients to answer (an .ics part); answering it changes the Event in the recipient's Calendar.
_Avoid_: Invite email, meeting request

**Reminder**:
A notice that Hyperbox shows a set time before an Event starts.
_Avoid_: Alarm, alert, notification (the notification is how a Reminder is shown)

### Booking

**Booking page**:
The public web page where other people pick a time with the Host (`book.<domain>/<name>/<event type>`; the domain is `HYPERBOX_DOMAIN` in `.cargo/config.toml` and the Worker's vars).
_Avoid_: Scheduling page, booking link page

**Event type**:
A kind of meeting that people can book ("30 min call"), with its length, place, questions and rules.
_Avoid_: Meeting type, template

**Booking**:
One meeting that an Invitee booked. It is also an Event in the Host's Calendar.
_Avoid_: Appointment, reservation

**Host**:
The Hyperbox user whom people book.
_Avoid_: Owner, organizer (the organizer is the Event's)

**Invitee**:
The person who books. An Invitee needs no account and no app.
_Avoid_: Guest, booker, customer

**Schedule**:
Named weekly hours when a Host can be booked ("Working hours", "Evenings"), with date overrides.
_Avoid_: Availability, hours

**Booking service**:
The Hyperbox web service that shows Booking pages and makes Bookings, separate from the app.
_Avoid_: Booking server, backend

### Agents

**Agent**:
An AI program on this computer (Claude Code, Codex, Cursor) that uses Hyperbox through MCP with its own key, which Hyperbox shows once and can stop at any time (docs/adr/0023).
_Avoid_: Bot, assistant, integration, client

**Agent access**:
What one Agent may do in each Account: separate actions for mail (search and read, mark, archive and move, delete, write drafts, change signatures, send) and calendar, set in Settings › AI; search and read (and see events) is the base of its group, and Later is what a new Account gets. The Hyperbox group holds the settings that are not an Account's (appearance and themes; compose, mail list and snippets; privacy and notifications), one box each.
_Avoid_: Permissions, scopes, grants

**AI backend**:
The AI agent program on this computer that Hyperbox runs for an AI task (Claude Code, Codex or OpenCode), with its own sign-in and the model chosen in Settings › AI; each task sends only what it needs (docs/adr/0024). In code `AiBackend`, driven by a `Driver`. An Agent uses Hyperbox; Hyperbox uses an AI backend.
_Avoid_: AI tool, AI provider, assistant, LLM

**Tool**:
What an AI backend's agent uses during a run: the shell, web search and fetch, files. A run has tools only when its task gives it a workspace (a signature run does; docs/adr/0024); its tool calls show in the AI log.
_Avoid_: tool for the AI backend itself

### Appearance

**Theme**:
The colors of the app, with a dark and a light version: Hyperbox, Desktop, a stock theme or the person's own (docs/adr/0019).
_Avoid_: Skin, color scheme (that is the desktop's or another app's)

**Mode**:
Which version of the Theme shows: System (as the desktop), Dark or Light.
_Avoid_: Theme (for dark or light), appearance

**Seed**:
The few colors a Theme is made from: an accent, a neutral and single colors. The theme engine makes every other color from them.
_Avoid_: Base colors, palette (the palette is all the colors)

### Keyboard

**Action**:
What a key does, with a stable id such as `mail.archive` (docs/adr/0029). An action can have several keys.
_Avoid_: command (that is the command palette's word for a row), shortcut (for the action)

**Keymap**:
Every action with its keys, the built-in ones and the person's own.
_Avoid_: keybindings, hotkeys

**Built-in key**:
A key an action has from the preset. It always stays; the person adds keys beside it.
_Avoid_: default key (it is not replaced)

**Preset**:
A set of built-in keys the person chooses: Hyperbox, Superhuman, Gmail or Thunderbird.
_Avoid_: layout (that is the keyboard's), scheme, profile

**Set aside**:
A key of the person's own that stays saved but does not work, because a built-in key of the preset needs it.
_Avoid_: disabled, removed

**Clash**:
Two keys that would answer the same press where both actions work: a conflict (refused), or a shadow (the narrower place takes the key there).
