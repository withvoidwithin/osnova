# OSNOVA Format 1

Editor version 0.0.6. All documents use UTF-8. A design folder contains exactly one `.osnova` file. Its initial name matches the workspace name. The file name and the display name can then change independently. The experimental `osnova.json` is outside this format even if it uses the same version marker. No migration is provided.

## Workspace layout

| Path | Purpose |
|---|---|
| `<name>.osnova` | [JSON manifest](workspace.schema.json), space hierarchy and shared settings |
| `spaces/<id>.json` | [Space content](space.schema.json), required even for an empty canvas |
| `content/markdown/<id>.md` | Text node or home page content |
| `.gitignore` | Creation adds `/.osnova/` and preserves existing lines |
| `.osnova/local.json` | Local JSON map from directory UUIDs to absolute paths. The file and individual entries are optional |
| `.osnova/write.lock` | Editor write lock |

Track the first four entries together in Git. Empty directories may be absent. Exclude the local folder from portable data. Original assets stay in place. Image Nodes reference mapped directories by UUID.

## Reading and writing

1. Validate the manifest against JSON Schema 2020-12. The `format` marker is `osnova/1`. Require a UUID `id`, a nonempty `name`, an `architecture` of ECS or OOP, and the `assets` and `spaces` arrays. Write UUIDs in lowercase with hyphens. Names may contain Cyrillic characters.
2. Each `assets` entry contains a UUID and a name. Directory UUIDs must be unique. Names must be nonempty and unique after trimming whitespace and converting to lowercase. Remapping a path preserves its UUID. Missing local mappings do not prevent opening a workspace.
3. Each space has a UUID unique among spaces, a name, `kind` set to `Canvas`, and a `parent` reference. An omitted or null parent indicates a root. Parents must precede their children. Array order determines sibling order. Duplicate names are allowed.
4. Read the corresponding JSON document for every space. The required `texts` array stores text nodes. An empty canvas contains `{"texts":[]}`. Each text node has a UUID, two `position` coordinates, a `size` in canvas units (width and height), and a `sizing` mode (Auto, AutoHeight or Fixed). All numbers must remain finite when converted to f32. Dimensions must be at least 1. New nodes start at 360 × 132 with AutoHeight.
5. The optional `home_text` UUID refers to the home page. An absent or null value indicates an empty page without a file. Text node and home page UUIDs share a single text namespace and must be unique. Each reference requires a corresponding Markdown file. The editor reads it on demand.
6. Explicit entries determine membership. Do not recover orphaned files by scanning directories after deletion. Renaming preserves IDs. Duplicating a node creates a new UUID and file. Save a copy preserves the IDs of active objects.
7. Preserve additional JSON fields at every object level, array order and the precision of unknown numbers. Reject unsupported versions and unknown required enum values without writing. Opening a workspace does not rewrite project files or execute their contents.

A space can also contain an optional `images` array. Each Image Node has a unique `id` in the node UUID namespace, a declared asset directory UUID in `root`, a UTF-8 relative `path` with forward slashes and the same `position` and `size` constraints as Text Nodes. Empty components, dot segments, backslashes, colons, NUL and trailing spaces or periods in components are invalid. The image stays external. A missing file or local mapping does not invalidate the document. An empty array may be omitted. Thumbnails, panel layouts and folder grouping preferences are local.

Optional `image_style` fields apply only to this node. `crop` is a normalized source rectangle [left, top, right, bottom] with values in [0, 1], default [0, 0, 1, 1]. Readers must check left < right and top < bottom. The cropped region is centered in the node using `fit` (default `"fit"` for contain, `"fill"` for cover or `"stretch"` for independent scaling). `rotation` is a finite clockwise angle in degrees around the box center, default 0. Position and size describe the unrotated box. `opacity` ranges from 0 to 1, default 1. Optional `radii` stores four nonnegative corner radii in canvas units, clockwise from the top left, default [0, 0, 0, 0]. Each radius is limited at render time to half the shorter side of the visible image before rotation. The default style may be omitted.

Schemas validate the structure of individual documents. Check ID uniqueness, parent order, file completeness, numeric representability and references separately. The editor saves changed Markdown files first, followed by space documents and finally the manifest. Each file replacement is atomic. There is no workspace-wide transaction.

## Test fixtures

- [North](../../tests/fixtures/format1/valid/North.osnova) opens without local mappings. DEV contains one text node with the text “Sprint”.
- [Cycle](../../tests/fixtures/format1/cycle/Cycle.osnova) has valid JSON structure but a space references itself. Reject it before reading the space file.
- [Invalid size](../../tests/fixtures/format1/bad-size.json) fails the space schema.

To test round trips, change a path, a coordinate and a text separately on isolated copies. Reopen each copy and check UUIDs, order, values and unknown fields. Only local.json, one space JSON file and one Markdown file should change in the respective cases.
