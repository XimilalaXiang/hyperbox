#pragma once

class QQmlApplicationEngine;
// Ends the event loop with `exit_code` when Qt cannot start the graphics of this engine's main
// window. Without this Qt aborts the process. Call after the engine loaded.
void hyperbox_app_exit_on_failed_graphics(QQmlApplicationEngine &engine, int exit_code);
