# OSNOVA — Game Design IDE

OSNOVA is a desktop integrated development environment for game design, specification and systems modeling. It is being developed to help designers connect game rules, data, interface layouts and assets in a single specification that developers and AI agents can use to implement the game. The editor uses Rust with a custom GPU-rendered interface.

[GitHub](https://github.com/withvoidwithin/osnova) · [Portable releases](https://github.com/withvoidwithin/osnova/releases)

## License

OSNOVA is free software licensed under the [GNU General Public License, version 3 only](LICENSE) (SPDX: `GPL-3.0-only`). You may use, modify, and redistribute the editor, including commercially, without paying royalties. When distributing covered builds, follow the GPL requirements for notices, licensing and corresponding source. OSNOVA comes without warranty.

Your own game designs and other original workspace content remain yours. Third-party components retain their respective licenses, including [Manrope under the SIL Open Font License 1.1](assets/fonts/OFL.txt). The full GPL is available in **Welcome → About → GNU GPL v3**.

## Run the editor

On Windows, install stable Rust (MSVC), Visual Studio C++ Build Tools and the Windows SDK. The desktop renderer requires an OpenGL driver. From the repository root run

```powershell
cargo run --release --locked
```

If rustup is installed without a PATH entry, run `& "$HOME\.cargo\bin\cargo.exe" run --release --locked`. The built application is `target/release/osnova.exe`. The portable build is a single executable. The full [Manrope license](assets/fonts/OFL.txt) is embedded and accessible through **Welcome → About → Third-party licenses**.

Click the OSNOVA logo to open **Welcome**. Choose **New workspace**, **Open workspace**, or one of five recent workspaces. The last workspace reopens on startup when available. Click the close button on Welcome to resume the active workspace. News & updates shows the installed version’s release notes offline. Repository and release links open GitHub in your browser. Support development is reserved until a support URL is available.

To create a workspace, enter a name, select two existing folders for design and assets, choose ECS or OOP and select **Create workspace**. **Open workspace** selects a `.osnova` file. You can also pass its path as the first command-line argument, for example `OSNOVA.exe "D:\Design\Northfall.osnova"`. This release does not read or migrate legacy osnova.json files.

Click the OSNOVA logo and use the gear beside a recent workspace to open **Workspace Settings** to edit the display name, architecture and asset directories. The initial directory is called Game. Use the plus icon to add a directory, the folder to browse and the disk to save. The minus clears a local path. The trash icon removes the shared entry without deleting files. After cloning, map folders on each computer. The display name can change without renaming the file.

On Windows, run the executable from its permanent location and click the link icon beside **.osnova file association** in Workspace Settings. Registration applies to the current user. Repeat after moving the executable. Windows may require selecting the app in Open with.

Click **+** in Explorer or right-click and choose **New Space**. The selected space becomes the parent. Click the workspace name in the sidebar or the home icon in the breadcrumb bar to return to the workspace before adding a root space. Blank canvas and Explorer clicks keep the active space open. Type over the selected name, then press Enter or click away. Ctrl+click is the primary edit gesture. Ctrl+click a space to rename it, or use **Rename** in its context menu. Double-clicking only selects the space. Esc cancels renaming and keeps the space. Right-click a row and choose **Delete Space** to remove it and its descendants after confirmation. Drag with the middle mouse button to pan. Hold Ctrl and scroll to zoom around the pointer (10–400%). Use the bottom-right canvas button to center all nodes and fit them in view (10–100%). On an empty canvas it resets the camera. Each space remembers its view locally.

Use **Find space** to search across collapsed branches. Matching spaces appear with their parents. Clear the field with Esc or the cross to restore the tree and enable reordering.

Drag an Explorer row to move the entire branch. Drop on the top or bottom edge of another row to place it before or after that space at the same level. Drop on the middle to nest it. Drop on the Explorer heading or empty area below the tree to return it to the root. Esc cancels the drag. Moving a branch keeps the current canvas open.

## Canvas nodes

A **node** is an item you can place and edit on a canvas. A **Text Node** contains Markdown. Its Rust type is `TextNode`. The workspace home page is a separate document.

Right-click a blank canvas and choose **Add Node → Text**. Start typing in the new node. In Live, hold Ctrl and click an existing node to edit it, then release Ctrl. Switching to Raw starts editing immediately. Click the raw text to resume without Ctrl. Esc or a click outside finishes editing. Hover over a node or edit its text to show the header. Its buttons fit the height to the text, switch between Live and Raw, or delete the node. The formatting toolbar floats at the bottom of the canvas while editing. Drag the node to move it or drag its edges to resize it. Right-click a node to choose **Size**, **Duplicate Node** or **Delete Node**. Outside text editing, drag from empty canvas to select fully enclosed nodes. Shift-click toggles a node and Shift-drag adds to the selection. Ctrl+A selects all nodes in the current space. Drag a selected node to move the group. Ctrl+D duplicates the selection and Delete removes it.

Use Ctrl+C or Ctrl+X, then Ctrl+V in any canvas in this workspace. The selection is centered at the pointer or at the center of the canvas when the pointer is outside it. You can also right-click a node to copy or cut and right-click empty canvas to paste. Cut nodes stay dimmed until pasted or canceled with Esc. The system clipboard holds a text marker. Node data stays in the editor.

Drop selected nodes onto another space in Explorer to move them together. The destination opens and the camera centers on the group. Moving keeps node IDs. Copying creates new node IDs and independent Markdown files for text. Images keep references to their original assets.

The workspace home page has a full-width Markdown editor below its title. Ctrl+click to edit or use the **</>** button to enter Raw. The home document is created on the first change. Text nodes and the home page show a vertical scrollbar when text overflows. A standalone `---` draws a full-width horizontal rule in Live.

Commit the `.osnova` manifest, `spaces/`, `content/` and `.gitignore` together. Local mappings and locks stay in the ignored `.osnova/` directory. See [OSNOVA Format 1](docs/specifications/format-1.md). Each text node has its own UTF-8 Markdown file. Format 1 stores text nodes in the existing `texts` array. Removing a node leaves the file on disk for recovery.

## Asset Browser and panels

Use **Panels** to show or hide Explorer, Viewport, Asset Browser and Preview. Drag a panel title toward another panel or an outside edge to preview its destination. Drop onto the center square for a separate window. Close that window to return it. Drag dividers to resize panels. **Layouts** opens the layout manager. Drag rows by their grips to assign F1 through F8 in order. Additional layouts remain available in the manager. The plus icon activates an unlocked copy of the current arrangement. Click a row to switch layouts or double-click to switch and close. A green dot marks the active layout. Ctrl-click any name to rename it. The trash icon deletes the selected layout when more than one exists. The circular arrows reset Default and Ultrawide, including renamed versions, and recreate missing presets. Copies are preserved.

All layouts automatically remember panel positions, sizes, visibility and separate windows locally for this workspace. The lock icon protects the arrangement while keeping panel content interactive. Separate windows use desktop coordinates to restore their monitor. On Windows, an unavailable position falls back to system placement.

**Settings** can merge matching folder paths. In list view, **Directory** always shows the configured source name. Search filters the current subtree. **Types** supports multiple formats and an icon for isolating one type. Switch between grid and list beside the thumbnail slider. Refresh after external changes. Click an asset, then use Space and the arrow keys to preview. PNG, JPEG, WebP and SVG are supported. Raster files above 64 MiB or 16384 pixels per side and SVG files above 4 MiB are not decoded. External SVG resources are disabled.

Use **Types** to toggle formats or isolate one with the circle on its right. The folder-plus button immediately creates a folder inside the selected directory and selects its name. For multiple matching sources, the button tooltip identifies the first destination. Right-click a folder to choose a specific source.

Ctrl-click a folder or file to rename it in place. Enter or leaving the field commits the name. Escape cancels the rename and leaves a newly created folder on disk. File extensions are preserved. For merged folders with multiple sources, use **Rename** under the desired source in the context menu. Moving requires a free destination on the same volume. Deleting sends the entire item to the system trash after confirmation. A directory can contain files outside the current filter. Remove Image Node references before renaming, moving or deleting referenced items.

Open a Space, then drag an image onto the Canvas or use **Add Image Node** in its context menu. **Add Node → Image** places the current browser selection at the menu location. Press Delete to remove the node without deleting the original file.

### Edit an Image Node

Select one image. Drag an edge or corner to resize (Shift keeps proportions, Alt resizes from the center). Drag just outside a corner to rotate (Shift snaps to 15°). Ctrl-drag an edge inward to crop or outward to restore the source. Drag a round handle to adjust corner radii or Alt-drag for a single corner. Use the slider beside the image or enter an opacity percentage.

The bottom toolbar changes how the image fits its frame (Fit, Fill or Stretch), resets the size and adjustments, replaces the source with the selected asset or reveals it in Asset Browser. Adjustments belong to the node. Text and images can be selected and transferred together.

## Checks

```powershell
cargo fmt --check
cargo build --release --locked
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
```

## Project documents

- [OSNOVA Format 1](docs/specifications/format-1.md) — file layout, schemas and examples.
- [Editor theme](assets/themes/dark.json) — colors, typography and dimensions. Rebuild the editor to apply changes.

Keep game workspaces and private assets outside this source tree.

## Git LFS

Run `git lfs install` once per machine before contributing binary assets. Photoshop, Blender and video files use LFS by extension. Place large raster images in a directory named `large-images/` at any depth, for example `assets/large-images/`. The [tracking rules](.gitattributes) use paths and extensions, with no automatic size threshold. Fonts, SVGs and ordinary images stay in Git.
