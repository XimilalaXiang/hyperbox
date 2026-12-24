# 0029: One keymap for every key of the app

Date: 2026-12-19. Status: accepted. Relates to 0003 (QML component rules), 0023 (the MCP server and agent access: a later change may give agents the keymap).

## Context
People asked to change the app's keys. Before this, about 120 `Shortcut` items and about 190 key hints wrote each key again in about 60 QML files, and the composer, the editor, the attachment tiles and the previewer read keys in their own handlers. The copies drifted: the shortcut sheet showed "View original Ctrl U", which no code had, and the reader found its archive action by the hint text "E". A key could not change in one place.

## Decision

### 1. The keymap is the one place a key is written
- `crates/keymap` (no Qt) holds every action: an id (`<area>.<action>`, such as `mail.archive`), the scopes where it works, and its built-in keys (`src/actions.rs`).
- QML reads it through the kit: `KeyAction { action: "mail.archive" }` is a `Shortcut` with all the action's keys, `Keymap.hint(id)` gives the first key as the design writes it, for a `Kbd` or a tooltip, and `Keymap.matches(id, event)` checks a key event in a control that reads its keys itself.
- The test `crates/keymap/tests/qml_literals.rs` fails on a key written in QML outside the keymap (in a `sequence`, a `kbd`, a menu `shortcut` or `KeyLabel.text`), on an action id the table does not have, and on an action no QML uses. Only the reserved keys may be written in QML (2).

### 2. Built-in keys stay; the person adds keys of their own
- An action can have any number of keys. Its built-in keys always stay: the person cannot remove them. The person adds keys beside them and removes only their own.
- The reserved keys (`RESERVED`: Esc, Tab, Enter, Space, the arrows, Home and End, the context-menu keys and the text keys Ctrl C, X, V, Z, Y, A) belong to the controls. The person cannot give them to an action: a list, a field or a menu would stop working. Built-in keys may use them where no control does (Enter opens the thread under the list's cursor).
- A key can have up to four steps (`G I`) where Qt's `Shortcut` reads it. A control that reads its keys itself (the editor, an attachment, the previewer, a dialog) and the composer take one step only.
- Where the person types (a composer, an editor, the signature window, a booking form), an action that works only there cannot take a key that types a character (a letter, a digit, a symbol or Space with no Ctrl, Alt or Meta; on macOS with Option too, as Option S types "ß"): the text field would take it.
- The person cannot take a key that the system takes before the app (`Os::takes`, `src/system.rs`). On macOS: log out (Command Shift Q), lock, force quit, the app and window switchers, hide, Spotlight, the input source, the screenshot keys, Mission Control and the keyboard navigation keys. On Windows and Linux: Alt Tab, Alt F4, the window menu, Ctrl Alt Delete and the Windows key or Super with any key (the desktop's). A key saved on another system stays saved and unused (found on the Mac, 2026-12-19: a test key Command Shift Q logged the session out).
- The composer's keys are Qt shortcuts, on while the focus is in the form. A key handler on the form never saw a key that a field types: Alt S typed an "s" in place of sending (found with real input, 2026-12-19).

### 3. Clashes
- Two keys clash only where both actions can work at the same time. Each scope says which scopes it overlaps (`Scope::overlaps`): Mail and Calendar never take keys together, so both can use `E`.
- The same key at the same level is a conflict. A key that is a shorter start of another (`G` and `G I`) is a conflict too: the longer key could never finish.
- The same key at different levels is a shadow only where the narrower scope's control claims its keys before any shortcut (`Scope::claims_keys`: the editor, an attachment, the previewer, a dialog and the macOS menu bar; each accepts the ShortcutOverride for its keys). It takes the key there (the editor's Ctrl K opens the link editor, not the command palette). A shadow is allowed and listed. Two Qt shortcuts on one key at any levels are a conflict: Qt then runs neither.
- A key of the person's own that conflicts with a built-in key is refused. One that conflicts with a key of their own is refused unless they ask to replace it; then the old key goes.
- The built-in keys have no conflicts and pass every rule a key of the person's own must pass, but the reserved keys: tests check both on every system. On macOS the menu bar's New Message shadows the calendar's Ctrl N (Cmd N), as before.

### 4. Saved keys
- Only the person's own keys are saved, as JSON (`[{ "action", "keys" }]`) in the settings file (`[keyboard] keymap`). A new built-in key reaches every action whose keys the person did not change.
- A load never writes. An entry that does not load (an action of a newer version, a text that is no key, a key that a new built-in key took, an entry that does not read) is listed in `problems` and saved again as it was, so a later version or a freed key can use it. A saved text that does not read at all is kept whole as one entry (`{ "unreadable": … }`). A reset of the action, or of all, drops them.

### 5. Presets
- A preset is a set of built-in keys (`src/presets.rs`): Hyperbox, the default (`DEFAULT_PRESET`), Superhuman, Gmail or Thunderbird, for a person who comes from there. Settings › Keyboard chooses it, and the shortcuts, the hints, the shortcut sheet, the menus and the palette follow at once, as they read the same table.
- A preset lists only the actions whose keys differ from the table (`ACTIONS`). An action it does not list keeps the table's keys, so a new action works in every preset. A new preset is one more entry of `PRESETS`. The tests check each preset on every system: it has no conflict, every action has a key, and its keys pass the rules of built-in keys.
- We did not copy the whole table for each preset (each new action would need a row in each), or make a preset a pile of keys of the person's own (a reset could not tell the two apart).
- The Superhuman preset takes the keys of Superhuman's own sheet (v8) for the actions Hyperbox has. A key that does something else in Superhuman goes from its action where the action has a key of Superhuman's (Ctrl A selects "from here" there, so Select all is Ctrl Shift A only). Reply all stays Shift R: Superhuman's Enter opens the thread here, in the same scope.
- The Gmail preset takes the keys of Gmail's own list (support.google.com/mail/answer/6594) by the same rule. Select all is `* A`, and Ctrl A stays, as Gmail's list does not have it. Gmail has a key for "read" and one for "unread" where Hyperbox has one action that changes between them, so both keys run it. U (back to the list) has no action: that is Esc, a reserved key (2).
- The Thunderbird preset takes the keys of Thunderbird's own key sets (the main window's, the composer's and the calendar's, en-US) by the same rule. Reply, Reply all and Forward have Ctrl keys there, so R, Shift R and F go from them; F and B move to the next and the previous message. New mail is Ctrl N only: Thunderbird's other key, Ctrl M, minimizes the window on macOS. Search is the quick filter (Ctrl Shift K); Ctrl K, Thunderbird's search of everything, stays the command palette. Pop out moves to Ctrl Shift P, as Send later takes Ctrl Shift Enter.
- The person's own keys stay when the preset changes. One that clashes with the new built-in keys is set aside: it goes to `problems` and stays saved, and it works again when the preset that left it free comes back. The page asks first and lists each such key (`preset_clashes`); the person switches or cancels. A key of the person's own never wins over a preset's key: built-in keys stay (2).
- A change of preset can be undone (one level, as the others): Undo puts back the preset and the keys it set aside. A reset goes back to the keys of the chosen preset.
- The choice is saved beside the keys (`[keyboard] preset`), empty while the person chose none. A preset this version does not have is the default one, and its name stays in the file until the person switches to another preset.

## Consequences
- A new key, or a key hint, names an action of the table; a new action goes in the table with its scopes, and the test shows a clash at once.
- Changing a built-in key is one line (one more for a preset that has its own), and every shortcut, hint, sheet and menu follows.
- Settings › Keyboard (2026-12-21, artboards Settings2Keyboard*) changes the person's own keys. The page asks the engine before each change: `check` runs every rule of `add` and writes nothing (an `add` calls it, so the two cannot differ), `press_text` turns a key event into one press, and the kit's `KeyRecorder` accepts the ShortcutOverride of every key while a row records, so no shortcut runs. Undo is one level: the bridge keeps a copy of the keymap from before a remove, a replace, a reset or a removed problem, and a plain add drops it.
- A saved entry that did not load keeps its problem and its saved text side by side (`problems[i]` belongs to `kept[i]`): a reset of an action and `remove_problem` take both together. The whole saved text has its own reasons (`saved_unreadable`, `saved_too_long`), and a key that the action now has built in is `duplicate_built_in`.
- On macOS a menu bar item takes an action's first key; a `KeyAction` with `firstKeyInMenu` takes its other keys.
- A control that reads its keys also tries a digit or symbol key without Shift, as Qt's shortcuts do (Ctrl 0 on an AZERTY keyboard is Ctrl Shift à).
