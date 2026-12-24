# User guide

How to use the parts of Hyperbox that need more than one line. For a first look, run the demo: `cargo run -- --demo`.

## Google Calendar

Open **Calendar** in the app rail and select your Gmail or Google Workspace account. Click **Connect** next to its address and approve read-only calendar access in your browser. This also works when the account uses a Gmail IMAP app password. Each account has its own calendar permission.

Choose **Day**, **Week** or **Month** to see your primary and shared calendars. Click an event to see guests and join a meeting. Click or drag an empty time slot in Day or Week to create an event. Add guests by email and select **Add Google Meet** if needed. Open an event you organize and choose **Edit** to change its details or guest list.

The first save asks for Google permission to write events. Saving guest changes sends invitation updates through Google. Open a new date range or choose **Refresh calendars** to fetch changes. You can read previously fetched dates offline. Saving changes currently requires a connection.

Choose **Does not repeat** in the new-event card to set a repeat schedule. For a custom schedule, choose the interval and when it ends. To act on an existing event, open its card, right-click it, or focus it and press <kbd>Shift</kbd>+<kbd>F10</kbd>. Invited guests can answer Yes, Maybe or No. Organizers can delete one occurrence, this and following occurrences, or the whole series. Removing an invitation from your own calendar is a separate action. For a future-only response on an open-ended invitation that has already started, use **Open in Google Calendar**. Hyperbox can apply the response directly to a finite invitation with up to 730 outstanding changes.

For a development build, enable the **Google Calendar API** in the Google Cloud project that owns your desktop OAuth client (see [Sign-in clients](../CONTRIBUTING.md#sign-in-clients-for-source-builds)). The app uses the same desktop client as Gmail sign-in. If the OAuth app is in Testing, use an account listed under its test users. [Google Calendar API setup](https://developers.google.com/workspace/calendar/api/quickstart/python#enable_the_api)

## View original

See a message exactly as it was sent: open its **More actions** menu and choose **View original**, or press <kbd>Ctrl</kbd>+<kbd>U</kbd>. Hyperbox downloads the original from your server and shows it in a window with four tabs:

- **Source**: the headers and the body with colors. <kbd>Ctrl</kbd>+<kbd>F</kbd> finds text, **Copy source** copies all of it, and **Save as .eml** saves it as a file that other mail apps open.
- **Parts**: each part of the message with its type, size and encoding. Preview a part, or save it.
- **Authentication**: what your server found when it checked the sender (SPF, DKIM and DMARC), in plain words. Hyperbox shows only results that your own server wrote.
- **Delivery path**: each server that moved the message, and how long each step took. A sender can write false steps, so Hyperbox marks the steps that your own server wrote.

## AI agents

Hyperbox has a built-in MCP server, so an AI agent on your computer (Claude Code, Codex, Cursor or another MCP client) can use your mail and calendar.

1. Open **Settings → AI** and turn on **Allow agents to connect**. It starts off.
2. Choose **Connect an agent**, then the agent (Claude Code, Codex or Other).
3. Choose its access in each account. Start with Read only: the agent's AI provider sees what the agent reads.
4. Choose **Make command**. For Claude Code and Codex, run the command once in a terminal. For another agent, choose **Show as MCP settings** and paste them in the agent's MCP settings (in most agents, a file named `mcp.json`). Hyperbox shows the key only once.

The agent can then search and read mail, read the text of text and PDF attachments, save attachments to `Downloads/Hyperbox`, organize threads, write drafts, and see and add events, as its access allows. For example: "Find this month's invoices and save the PDFs in a folder named Invoices." A saved file never replaces a file, and Hyperbox does not save files that run code (programs, scripts, installers).

Each agent's page shows its recent activity for 30 days, with **Undo**. **Make a new key** stops the old command, and **Remove agent** ends its access at once. Sending mail and answering or sending invitations are refused in this version: do them in Hyperbox. See [ADR 0023](adr/0023-mcp-server-and-agent-access.md).

## Sender photos

The thread list and message headers share one avatar cache in the mail profile at `cache/avatars/avatars.sqlite3`. Hyperbox checks the sender's address against local Evolution address books. Building with the `libebook-1.2` development files enables that source on Linux. Initials show while a lookup runs or when no photo is available.

In **Settings → General**, turn on **Company logos** to look up company domains, or **Gravatar photos** to look up a hash of the sender's address. Both switches start off. **Senders with no photo** chooses what shows when no source has a photo: initials (the default), or a picture that [DiceBear](https://www.dicebear.com) draws from a hash of the address, in one of seven styles. The hash is salted for each computer, so it differs from the one Gravatar gets. Builds read `HYPERBOX_LOGO_DEV_TOKEN` from the project-root `.env` file (or the build environment in CI). Only the Logo.dev publishable key (`pk_…`) goes into the executable. Users can turn on company logos without a key of their own. [Logos provided by Logo.dev](https://www.logo.dev).

## Desktop notifications

Hyperbox sends new-mail alerts to the desktop notification service: the freedesktop notification service on Linux, Notification Center on macOS, Windows notifications on Windows. The system controls their look, sound and Do Not Disturb. Use **Settings → Notifications** to choose which accounts can send alerts. On Linux, notifications need the desktop entry; on macOS, allow them at the first start; on Windows, they are in Settings › System › Notifications › Hyperbox. See [Install](install.md).

## Theme

**Settings → Appearance → Theme → System** follows your desktop: light or dark, and its accent color. On macOS and Windows, Hyperbox reads the system appearance and accent color. On Linux, it reads the XDG portal, KDE's `kdeglobals` and a [matugen](https://github.com/InioX/matugen) palette file; the template is in `crates/desktop/matugen/`. See [ADR 0005](adr/0005-system-theme-from-the-desktop.md).
