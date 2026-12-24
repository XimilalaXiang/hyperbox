#pragma once

#include <QtCore/QString>

// Puts a file that is on this computer on the clipboard (attachments.md "Copy"): its URL for file
// managers (text/uri-list and GNOME's x-special/gnome-copied-files) and, for an image, the image
// itself for editors and chats. Call on the GUI thread; `path` is a local file.
void hyperbox_app_copy_file(const QString &path, bool image);

// On the GUI thread, returns local file URLs as a JSON array. An image becomes a private PNG
// snapshot that remains available for asynchronous copying. Plain text returns an empty string.
QString hyperbox_app_clipboard_attachments();

// Safe on the draft import worker.
QString hyperbox_app_file_mime(const QString &path);

// Puts text on the clipboard. Call on the GUI thread.
void hyperbox_app_copy_text(const QString &text);
