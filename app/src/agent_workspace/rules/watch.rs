#![cfg(not(target_family = "wasm"))]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use notify_debouncer_full::notify::{RecursiveMode, WatchFilter};
use warpui::{Entity, ModelContext, ModelHandle};
use watcher::{BulkFilesystemWatcher, BulkFilesystemWatcherEvent};

const DEBOUNCE: Duration = Duration::from_millis(500);

/// Watches the directory holding `file` and calls `on_change` when `file` is written, replaced,
/// moved or removed.
pub(crate) fn watch_file_parent<T: Entity>(
    file: &Path,
    ctx: &mut ModelContext<T>,
    on_change: impl Fn(&mut T, &mut ModelContext<T>) + 'static,
) -> Option<ModelHandle<BulkFilesystemWatcher>> {
    let dir = file.parent()?.to_path_buf();
    let name = file.file_name()?.to_os_string();
    watch_dir(
        &dir,
        move |path| path.file_name() == Some(name.as_os_str()),
        ctx,
        on_change,
    )
}

/// Watches `dir` (created when missing, not recursive) and calls `on_change` when an event touches
/// a path accepted by `accept`.
pub(crate) fn watch_dir<T: Entity>(
    dir: &Path,
    accept: impl Fn(&Path) -> bool + Send + Sync + 'static,
    ctx: &mut ModelContext<T>,
    on_change: impl Fn(&mut T, &mut ModelContext<T>) + 'static,
) -> Option<ModelHandle<BulkFilesystemWatcher>> {
    if let Err(err) = std::fs::create_dir_all(dir) {
        log::warn!("Failed to create the agent workspace source directory: {err}");
        return None;
    }
    let accept = Arc::new(accept);
    let watcher = ctx.add_model(|ctx| BulkFilesystemWatcher::new(DEBOUNCE, ctx));
    let event_filter = accept.clone();
    ctx.subscribe_to_model(&watcher, move |me, _, event, ctx| {
        if event_touches(event, |path| event_filter(path)) {
            on_change(me, ctx);
        }
    });
    let registration = watcher.update(ctx, |watcher, _| {
        watcher.register_path(
            dir,
            WatchFilter::with_filter(
                Arc::new(|_: &Path| true),
                Arc::new(move |path: &Path| accept(path)),
            ),
            RecursiveMode::NonRecursive,
        )
    });
    ctx.spawn(registration, |_, result, _| {
        if let Err(err) = result {
            log::warn!("Failed to watch the agent workspace source directory: {err}");
        }
    });
    Some(watcher)
}

fn event_touches(event: &BulkFilesystemWatcherEvent, accept: impl Fn(&Path) -> bool) -> bool {
    event
        .added
        .iter()
        .chain(event.modified.iter())
        .chain(event.deleted.iter())
        .chain(event.moved.iter().flat_map(|(to, from)| [to, from]))
        .any(|path| accept(path))
}

#[cfg(test)]
#[path = "watch_tests.rs"]
mod tests;
