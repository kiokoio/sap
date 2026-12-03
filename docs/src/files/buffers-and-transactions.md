# Buffers and transactions

## In-memory buffers

`files::mem_files` holds editable buffers. A buffer is backed by a CRDT document, so two
replicas editing the same file concurrently converge rather than clobbering each other, and
an edit can be sent to a peer as a compact update rather than a whole file.

`MemFileGuard` owns the open buffers and borrows the store behind them. It is the type the
`memfile_*` operations take:

```rust
use saps::files::files::mem_files::guard::MemFileGuard;

let store = BlockingDiskIo;
let mut guard = MemFileGuard::new(&store);

guard.add_file(&path)?;                 // open a buffer, seeded from the store
let file = guard.get_file(&path)?;      // opens it first if it is not resident
guard.snapshot()?;                      // flush every open buffer back to the store
```

| Method | Does |
|---|---|
| `new(&store)` | opens a guard over a store |
| `add_file(&path)` | loads a file into a buffer |
| `get_file(&path)` | returns `&mut MemFile`, opening it if needed |
| `load_all(folder)` | opens every file under a folder |
| `is_resident(&path)` | whether a buffer is open, without opening one |
| `reset_file(&path)` | discards buffered edits, reloading from the store |
| `drop_file(&path)` / `drop_dir(&folder)` | closes buffers without saving |
| `apply_transaction(&path, &tx)` | applies an edit batch, returns the CRDT update |
| `apply_transactions(...)` | the same for several files at once |
| `snapshot()` | saves every open buffer |
| `store()` | the store the guard borrows |

`AsyncMemFileGuard` is the same API against an `AsyncFileIo` engine, with the IO-touching
methods `async`.

A single buffer, if you want one without a guard, is `MemFile`. It builds
`from_string`, `empty`, `from_file`, or `from_state` (a peer's encoded document), edits via
`insert_char` / `insert_text` / `delete_char` / `delete_range`, reads via `contents()`, and
writes back with `save()`. `flush_on_drop` makes it save when it goes out of scope.

## Transactions

An edit batch travels as a `kernel::transaction::Transaction` — an ordered list of insert,
delete and swap operations against line/column positions. The list exists so a multi-edit
change (a find-and-replace touching several places) moves as one unit:

```rust
use saps::kernel::transaction::{CursorIndex, DeleteSlice, InsertSlice, Operation, Transaction};

let tx = Transaction::new(vec![
    Operation::Insert(InsertSlice {
        position: CursorIndex { line: 0, col: 0 },
        content: "// header\n".to_string(),
    }),
    Operation::Delete(DeleteSlice {
        position: CursorIndex { line: 4, col: 0 },
        length: 12,
    }),
]);

let update: Vec<u8> = guard.apply_transaction(&path, &tx)?;
```

Operations apply in list order, each resolved against the buffer as it stands after the
earlier ones — so a later operation's position has to account for the edits before it.

The returned `Vec<u8>` is the CRDT update the transaction produced: the minimal diff a
replica needs to arrive at the same state. Broadcast that rather than the file.

The `kernel` module these types live in is part of the crate's **baseline** — it needs no
feature and pulls no dependencies beyond serde, so a wasm frontend and a native server can
name the same types without either paying for the other's stack. Enable the `wasm` feature
and `CursorIndex` gains a `#[wasm_bindgen]` export so JavaScript can construct one directly.

## Sending open buffers to a joining peer

`MemFileStreamer` walks a guard's open buffers and yields each one's whole-document state,
which is what a client joining a session needs in order to catch up:

```rust
use saps::files::files::mem_files::streamer::MemFileStreamer;

let streamer = MemFileStreamer::new(&guard);
for (relative_path, state) in streamer.states() {
    send_to_peer(relative_path, state);
}
```

`count()` and `is_empty()` report how many buffers are open without materialising them.
