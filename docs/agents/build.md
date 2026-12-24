# Build lessons

- **A new QML file** in `crates/app/qml` goes in the `qml_files` list of `crates/app/build.rs` (the kit crate registers its files itself). `hb.py` reads QML from source and finds it anyway; only a compiled build then fails with "X is not a type". After you add an app QML file, start the compiled app once with `--demo`.
- Write the QML files first: a name in `qml_files` with no file ends the build with "Could not canonicalize path".
- **One C++ function, one bridge**: a function declared in two `#[cxx_qt::bridge]` modules gives "duplicate symbol cxxbridge1$…" at link. Declare it once and call it through `crate::<module>::qobject::<function>`.
- **Qt upgrades**: cargo does not compile C++ again when Qt changes. Old cxx-qt objects then link with new app objects, and the app crashes in inline Qt code (`QList::append`, `QArrayDataPointer`). `tools/hb.py` and `slot.py warm` keep the Qt version in `target/qt-version` and clean the cxx-qt packages when it changes; a plain `cargo build` does not.
- **sccache and new C++ members**: the generated `qmltyperegistration` includes the header only through `__has_include`, so the cache misses a member change, QML allocates the old size, and the app crashes in the new member. The same stale objects can hide a new argument of a cxx-qt signal (QML gets `undefined`). After you change a C++ class's members or signals, build with `SCCACHE_RECACHE=1 python3 tools/hb.py build capture`.
- **sccache across slots**: sccache strips the slot paths, so it can serve an object that another slot compiled from the same source against its own headers. After a change to a header only (for example under `crates/render`), `touch` one of the `.cpp` files that include it and build with `SCCACHE_RECACHE=1`.
- After a break-check, the restored file must get a new modification time (an edit does; a copy from a backup may not), or cargo keeps the broken build.
- `/tmp` has a quota that other sessions fill. Put large tool outputs and `TMPDIR` on `/home` (for example `~/.cache/hbtmp`).
- `pgrep -f` and `pkill -f` match the shell that runs them. Find a process with `pgrep -x` and check its executable before you end it.
