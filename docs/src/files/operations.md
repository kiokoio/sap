# File and folder operations

## File operations

Every operation is a module under `api::files`, and each module holds the same operation
written for each execution context. They are separate functions rather than one function
branching at runtime because the contexts have genuinely different signatures — an async
engine has to be awaited, and a buffered write has to reach the open buffer rather than the
store behind it.

| Operation | `blocking` | `asynchronous` | `memfile_blocking` | `memfile_asynchronous` |
|---|:-:|:-:|:-:|:-:|
| `read` | ● | ● | ● | ● |
| `write` | ● | ● | ● | ● |
| `copy` | ● | ● | ● | ● |
| `delete` | ● | ● | ● | ● |
| `move_file` | ● | ● | ● | ● |
| `exists` | ● | ● | ● | ● |
| `apply_transaction` | | | ● | ● |

The `blocking` and `asynchronous` variants take the engine directly; the `memfile_*`
variants take a `MemFileGuard` instead and go through the live buffer, so an unsaved edit
is visible to a read.

```rust
use saps::files::adapters::file_paths::file_path_str;
use saps::files::api::files::{delete, exists, read, write};
use saps::files::engines::blocking_io::disk::BlockingDiskIo;

let path = file_path_str("/srv/project", "src/main.rs")?;

write::blocking(&BlockingDiskIo, &path, "fn main() {}")?;
let contents: String = read::blocking(&BlockingDiskIo, &path)?;
let there: bool = exists::blocking(&BlockingDiskIo, &path);
delete::blocking(&BlockingDiskIo, &path)?;
```

The async form is the same call shape against an async engine:

```rust
use saps::files::engines::async_io::mem::AsyncMemIo;

let store = AsyncMemIo::new();
write::asynchronous(&store, &path, "fn main() {}").await?;
let contents = read::asynchronous(&store, &path).await?;
```

Note `exists` returns a bare `bool` rather than a `Result` — a storage failure and a
missing file are the same answer to the question being asked.

## Folder operations

`api::folders` mirrors the same shape. The read-only listings and `create_folder` have no
buffered form, because there is no buffer state for them to consult:

| Operation | `blocking` | `asynchronous` | `memfile_blocking` | `memfile_asynchronous` |
|---|:-:|:-:|:-:|:-:|
| `child_files` | ● | ● | | |
| `child_folders` | ● | ● | | |
| `all_child_files` | ● | ● | | |
| `create_folder` | ● | ● | | |
| `exists` | ● | ● | | |
| `copy` | ● | ● | ● | ● |
| `delete` | ● | ● | ● | ● |
| `move_folder` | ● | ● | ● | ● |

`child_files` and `child_folders` list one level; `all_child_files` walks the whole subtree.

```rust
use saps::files::adapters::file_paths::folder_path_str;
use saps::files::api::folders::{all_child_files, child_folders, create_folder};

let dir = folder_path_str("/srv/project", "src")?;

create_folder::blocking(&BlockingDiskIo, dir.clone())?;
let immediate: Vec<Path<FolderPath>> = child_folders::blocking(&BlockingDiskIo, dir.clone())?;
let everything: Vec<Path<FilePath>> = all_child_files::blocking(&BlockingDiskIo, dir)?;
```

The buffered variants of `copy`, `delete` and `move_folder` need an engine that does both
halves, so they are bound as `S: FileIo + FolderIo` — moving a folder has to move the open
buffers inside it, not just the directory entry.

## Resolving a module path

`api::mods::extract_path` resolves a module reference to the file that declares it,
trying `<name>.<ext>` first and then `<name>/mod.<ext>`. It exists because that two-candidate
lookup is the same in every language with a module system, and doing it by hand at each call
site means probing existence twice everywhere:

```rust
use saps::files::api::mods::extract_path;

let resolved = extract_path::blocking(&BlockingDiskIo, "/srv/project", "models/user")?;
```

All four variants are present (`blocking`, `asynchronous`, `memfile_blocking`,
`memfile_asynchronous`).
