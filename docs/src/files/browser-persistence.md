# Browser persistence

Behind `files-indexed-db`, `files::mem_files::browser_state` is a ready-made buffer store
for a browser client — a module-level set of buffers persisted to IndexedDB, so a page
reload does not lose unsaved edits:

| Function | Does |
|---|---|
| `configure_persistence(db_name)` | points the state at an IndexedDB database |
| `insert_file_from_string(path, contents)` | opens a buffer from text |
| `insert_file_from_state(path, state)` | opens a buffer from an origin's encoded state |
| `read_file(path)` | the buffer's current contents |
| `write_transaction_to_file(path, tx)` | applies an edit batch, returns the update to broadcast |
| `apply_update_to_file(path, update)` | merges a peer's update in |
| `subpaths_of(folder)` | the open buffers under a folder |
| `remove_file(path)` / `wipe_state()` | drops one buffer, or all of them |
| `flush_all()` | persists every buffer to IndexedDB |
