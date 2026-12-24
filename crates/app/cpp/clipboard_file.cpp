#include "clipboard_file.h"

#include <thread>

#include <QtCore/QDir>
#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QMetaObject>
#include <QtCore/QMimeData>
#include <QtCore/QMimeDatabase>
#include <QtCore/QPointer>
#include <QtCore/QTemporaryDir>
#include <QtCore/QUrl>
#include <QtCore/QUuid>
#include <QtGui/QClipboard>
#include <QtGui/QGuiApplication>
#include <QtGui/QImageReader>
#include <QtGui/QPixmap>

void hyperbox_app_copy_file(const QString &path, bool image)
{
    // The image decodes on its own thread; the clipboard is set on the GUI thread.
    std::thread([path, image] {
        QImage decoded;
        if (image) {
            QImageReader reader(path);
            // The same limit as the previewer (S8): no image over 100 megapixels is decoded.
            const QSize size = reader.size();
            if (size.isValid() && qint64(size.width()) * size.height() <= 100'000'000)
                decoded = reader.read();
        }
        QPointer<QCoreApplication> app = QCoreApplication::instance();
        if (!app)
            return;
        QMetaObject::invokeMethod(app, [path, decoded] {
            const QUrl url = QUrl::fromLocalFile(path);
            auto *data = new QMimeData;
            data->setUrls({url});
            data->setData(QStringLiteral("x-special/gnome-copied-files"),
                          QByteArrayLiteral("copy\n") + url.toEncoded());
            if (!decoded.isNull())
                data->setImageData(decoded);
            QGuiApplication::clipboard()->setMimeData(data);
        }, Qt::QueuedConnection);
    }).detach();
}

QString hyperbox_app_clipboard_attachments()
{
    const QMimeData *data = QGuiApplication::clipboard()->mimeData();
    if (!data)
        return {};

    QList<QUrl> urls = data->urls();
    if (urls.isEmpty() && data->hasFormat(QStringLiteral("x-special/gnome-copied-files"))) {
        const QList<QByteArray> lines = data->data(QStringLiteral("x-special/gnome-copied-files")).split('\n');
        for (qsizetype index = 1; index < lines.size(); ++index)
            urls.append(QUrl::fromEncoded(lines.at(index).trimmed()));
    }
    QJsonArray localFiles;
    for (const QUrl &url : urls) {
        if (url.isLocalFile())
            localFiles.append(url.toString(QUrl::FullyEncoded));
    }
    if (localFiles.isEmpty() && data->hasImage()) {
        const QVariant value = data->imageData();
        QImage image = qvariant_cast<QImage>(value);
        if (image.isNull())
            image = qvariant_cast<QPixmap>(value).toImage();
        if (image.isNull())
            return {};

        // Each paste keeps its own image.png until the asynchronous draft copy has finished.
        // QTemporaryDir creates the parent owner-only and removes all snapshots on process exit.
        static const QTemporaryDir snapshots(QDir::tempPath() + QStringLiteral("/hyperbox-paste-XXXXXX"));
        if (!snapshots.isValid())
            return {};
        const QString subdir = QUuid::createUuid().toString(QUuid::WithoutBraces);
        const QDir parent(snapshots.path());
        if (!parent.mkdir(subdir))
            return {};
        const QString path = parent.filePath(subdir + QStringLiteral("/image.png"));
        if (!image.save(path, "PNG")) {
            QDir(parent.filePath(subdir)).removeRecursively();
            return {};
        }
        localFiles.append(QUrl::fromLocalFile(path).toString(QUrl::FullyEncoded));
    }
    return localFiles.isEmpty() ? QString() : QString::fromUtf8(QJsonDocument(localFiles).toJson(QJsonDocument::Compact));
}

QString hyperbox_app_file_mime(const QString &path)
{
    return QMimeDatabase().mimeTypeForFile(path).name();
}

void hyperbox_app_copy_text(const QString &text)
{
    QGuiApplication::clipboard()->setText(text);
}
