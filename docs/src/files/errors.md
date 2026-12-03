# Errors

Every operation returns `errors::file::FileError`. One enum covers the whole module rather
than a type per layer, because a caller reading a file does not want to match on a
different error depending on whether the bytes came off a disk, a key-value store, or
IndexedDB:

| Variant | Means |
|---|---|
| `Io { path, message }` | the storage engine failed |
| `Path { path, message }` | the path was not well formed for the operation |
| `MemFile { path, message }` | an in-memory buffer operation failed |
| `Graph { message }` | a file-graph operation failed |

The backend's message is carried through unchanged, never reformatted — a missing file
really does read `No such file or directory (os error 2)`, because callers and their tests
match on that exact text.

`FileError` converts into `SapsError`, so a handler can lift a file failure straight into
an HTTP response with `?`:

```rust
use saps::errors::saps::SapsError;

async fn get_file(path: Path<FilePath>) -> Result<String, SapsError> {
    Ok(read::blocking(&BlockingDiskIo, &path)?)
}
```

An ill-formed path becomes a `400`; IO, buffer and graph failures become a `500`. Outcomes
that depend on intent rather than mechanism — a `404` for a file the caller expected to
exist, a `409` for one that already does — are yours to raise from your own `exists` check,
because only the handler knows which of those a missing file means.
