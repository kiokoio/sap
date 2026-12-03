# Engines and the IO traits

## Engines

An engine is a value you pass in rather than a global, so the same operation runs against a
real disk in production and an in-memory double in a test without the operation knowing
which it got.

| Engine | Feature | Construction | Backing |
|---|---|---|---|
| `engines::blocking_io::disk::BlockingDiskIo` | `files` | `BlockingDiskIo` (unit struct) | the real filesystem |
| `engines::blocking_io::mem::BlockingMemIo` | `files` | `BlockingMemIo::new()` | a map in memory |
| `engines::async_io::mem::AsyncMemIo` | `files` | `AsyncMemIo::new()` | a map in memory, async |
| `engines::blocking_io::kv::KvBlockingIo` | `files-kv` | `KvBlockingIo::new(path)?` | an embedded redb database |
| `engines::async_io::indexed_db::IndexedDbIo` | `files-indexed-db` | `IndexedDbIo::new(db_name).await?` | browser IndexedDB |

The in-memory engines exist for tests: swapping `BlockingDiskIo` for `BlockingMemIo::new()`
gives a test an isolated filesystem with no temp directory and no cleanup.

`engines::async_io::indexed_db::delete_database(name).await?` drops a whole IndexedDB
database, for wiping browser state.

## The IO traits

The engines implement four traits, and every operation in `api` is generic over one of
them. You rarely call these directly — `api` is the layer meant for application code — but
they are what you implement to add a storage backend of your own.

| Trait | Methods |
|---|---|
| `io::file::FileIo` | `read_file`, `write_file`, `exists`, `delete_file`, `move_file`, `copy_file` |
| `io::folder::FolderIo` | `child_files`, `child_folders`, `all_child_files`, `create_folder`, `folder_exists`, `delete_folder`, `move_folder`, `copy_folder` |
| `io::async_file::AsyncFileIo` | the `FileIo` set, `async` |
| `io::async_folder::AsyncFolderIo` | the `FolderIo` set, `async` |
