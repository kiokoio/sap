# Files

File and folder operations behind one API, so the code that reads or writes a file does not
need to know where the bytes actually live. The same call runs against a real disk on a
server, an embedded key-value store, an in-memory double in a test, or the browser's
IndexedDB in a wasm build.

This is not the postgres-backed blob store in the [Roadmap](../roadmap.md) — that stores file
*records* (bytes plus owner, size, content-type) as rows in your database. This module is
the layer below it: paths, directories, and file contents on whatever storage you point it
at.

The module is off by default. Enable the feature that matches your storage:

| Feature | Adds | Target |
|---|---|---|
| `files` | typed paths, the IO traits, the disk and in-memory engines, in-memory buffers | any |
| `files-kv` | the redb-backed key-value engine | native |
| `files-indexed-db` | the browser IndexedDB engine and the browser state helpers | wasm only |

```toml
[dependencies]
# a server reading and writing real files
saps = { version = "0.5", features = ["files"] }

# a browser build
saps = { version = "0.5", default-features = false, features = ["files-indexed-db"] }
```

`files-kv` and `files-indexed-db` both imply `files`. The IndexedDB modules are
additionally gated on `target_arch = "wasm32"`, so enabling the feature in a build that
also targets native will not break the native half — those modules simply are not there.
