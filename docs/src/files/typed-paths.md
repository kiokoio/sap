# Typed paths

A file path and a folder path are different types. `Path<FilePath>` and `Path<FolderPath>`
share one struct parameterised by a marker, so a function that takes a folder cannot be
handed a file by mistake, and the compiler catches it rather than the filesystem.

A path is always split into two halves: the **root** it lives under, and the part
**relative** to that root. Keeping them apart is what lets the same relative path be
resolved against a real project directory on a server and against a bare key prefix in
IndexedDB, without the calling code changing.

```rust
use saps::files::paths::{FilePath, FolderPath, Path};

// root + relative, kept separate
let file = Path::<FilePath>::build("/srv/project".to_string(), "src/main.rs".to_string())?;

// or one whole path, when there is no meaningful root
let file = Path::<FilePath>::new("/srv/project/src/main.rs")?;

// or from a tuple
let file: Path<FilePath> = ("/srv/project".to_string(), "src/main.rs".to_string()).try_into()?;
```

Navigating between the two types is explicit, and each step is fallible because it can walk
off the root:

```rust
let folder: Path<FolderPath> = file.clone().into_parent_folder()?;
let sibling: Path<FilePath> = folder.clone().into_child_file("lib.rs")?;
let nested: Path<FolderPath> = folder.into_child_folder("models")?;
```

Reading a path back:

| Method | Returns |
|---|---|
| `relative()` | `&std::path::Path` — the part below the root |
| `relative_string()` | `String` — the same, owned |
| `root_string()` | `String` — the root it was built against |
| `extension()` | `Option<String>` — file paths only |
| `set_extension(&str)` | replaces the extension in place, file paths only |

Two file paths compare and hash on their **relative** part, so the same file reached
through two different roots is treated as the same file — which is what a buffer map keyed
by path needs.

## Building paths from a root

`adapters::file_paths` is the ergonomic front door when the root and the relative path are
already separate values, which is the usual case in a handler:

```rust
use saps::files::adapters::file_paths::{file_path, file_path_str, folder_path, folder_path_str};

let a = file_path_str("/srv/project", "src/main.rs")?;   // &str root
let b = folder_path_str("/srv/project", "src")?;
let c = file_path(project_dir, "src/main.rs")?;          // &std::path::Path root
let d = folder_path(project_dir, "src")?;
```
