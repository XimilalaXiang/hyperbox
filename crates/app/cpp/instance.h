#pragma once
class QQmlApplicationEngine;
class QString;
void hyperbox_app_activate_window(const QString &token);
void hyperbox_app_watch_launcher(QQmlApplicationEngine &engine, int socket);
void hyperbox_app_launch(const QString &token, bool compose, const QString &mailto);
void hyperbox_app_notification_activated();
