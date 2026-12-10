# Turn format, version 1

Status: draft. It becomes stable when M1 ships.

Every change to a vault belongs to a turn. Turns are stored as plain files, so other tools can read the history without NOMOJI.

## Files

```
.nomoji/turns/YYYY/MM/<turn-id>.changes.json   every turn
.nomoji/turns/YYYY/MM/<turn-id>.md             turns with a memo
```

`<turn-id>` is a ULID. `YYYY/MM` is the UTC month encoded in it.

## Change record

```json
{
  "format": 1,
  "turn": "01JF8Z3K2Q9XA7T4V6W8Y0B2C4",
  "actor": "human:local",
  "scope": ["Projects/Atlas.md"],
  "state": "completed",
  "started": "2026-12-09T19:04:11-07:00",
  "completed": "2026-12-09T19:06:52-07:00",
  "changes": [
    {
      "op": "modified",
      "path": "Projects/Atlas.md",
      "before": { "sha256": "…", "bytes": 812 },
      "after": { "sha256": "…", "bytes": 845 },
      "diff": "@@ -1,3 +1,4 @@\n…"
    }
  ]
}
```

| Field       | Meaning                                                                                                       |
| ----------- | ------------------------------------------------------------------------------------------------------------- |
| `actor`     | `human:<id>`, `agent:<id>` or `external`                                                                      |
| `scope`     | Globs over vault paths                                                                                        |
| `state`     | `requested`, `granted`, `active`, `completed`, `abandoned` or `reverted`                                      |
| `completed` | Null until the turn ends                                                                                      |
| `op`        | `created`, `modified`, `renamed` or `deleted`                                                                 |
| `from`      | The previous path. Only on `renamed`                                                                          |
| `before`    | Null when `created`                                                                                           |
| `after`     | Null when `deleted`                                                                                           |
| `diff`      | Unified diff from `before` to `after`. Null if either side is not UTF-8, or if the earlier content is unknown |

Paths are relative to the vault and separated by `/`. Hashes cover the file's exact bytes. Several saves to one file in one turn are one change, from the first `before` to the last `after`. A file that was moved and edited in one turn is one `renamed` change whose `before` and `after` differ.

Readers must reject a `format` they do not know and ignore fields they do not know.

## Write order

1. Write the intended change to `.nomoji/journal.json`.
2. Write the change record.
3. Write the note atomically.
4. Remove the journal when the turn ends.

If NOMOJI stops before step 4, the next open compares the disk with the journal. A change whose `after` is on disk happened and is kept. One with no evidence that it was written is dropped. Any other difference is recorded as an `external` turn.

Turn ids sort in the order the turns began, even if the clock goes back.

Files that are only in cloud storage are not read, so they have no history until something downloads them. Moving one downloads it. Deleting one that was never read leaves no record.

## Drafts

Text that cannot be saved to its note yet, because of a conflict or a failed save, is kept in `.nomoji/drafts.json` as an object from note path to text. It is removed once the text is saved or discarded. A draft is not a change, so it has no record.

## Memo

Markdown with YAML frontmatter. Required for agent turns, optional for human turns.

| Key                                                        | Meaning                                                |
| ---------------------------------------------------------- | ------------------------------------------------------ |
| `turn`, `actor`, `scope`, `started`, `completed`, `status` | As in the change record, with `status` holding `state` |
| `changes`                                                  | List of `{ path, op }`                                 |
| `links_added`                                              | List of wikilinks                                      |
| `open_questions`                                           | List of strings                                        |
| `next`                                                     | `{ suggested_actor, reason }`                          |
