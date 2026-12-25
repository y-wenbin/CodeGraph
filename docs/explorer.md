# Explorer guide

The Explorer is the visual side of CodeGraph. It is inside the `codegraph` binary, so there is nothing more to install.

```sh
codegraph serve
```

Open <http://127.0.0.1:7420>. The page updates when you save a file. The word **Live** at the top shows that it is connected.

## Find anything

Press <kbd>⌘K</kbd> (or <kbd>Ctrl K</kbd>) and type a symbol, a button, a ticket or a view.

- <kbd>↵</kbd> opens the result.
- <kbd>⌘ ↵</kbd> opens its impact.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-search-dark.png">
  <img src="assets/images/explorer-search-light.png" alt="Search for cycles">
</picture>

## Map: how is this codebase put together?

Every symbol is on the map. The three layouts answer different questions.

| Layout | Use it to see | How to read it |
| --- | --- | --- |
| **Ring** | What depends on what | Each spike is a symbol. Threads join files that use each other. |
| **Web** | What belongs together | Symbols that use each other sit close together. |
| **Tree** | What rests on what | Each layer uses the layers below it. |

![Ring, Web and Tree](assets/gifs/map.gif)

The Ring layout:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-ring-dark.png">
  <img src="assets/images/explorer-ring-light.png" alt="The Ring layout showing every symbol around the circle and threads between files">
</picture>

The Web layout:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-web-dark.png">
  <img src="assets/images/explorer-web-light.png" alt="The Web layout">
</picture>

The Tree layout:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-tree-dark.png">
  <img src="assets/images/explorer-tree-light.png" alt="The Tree layout">
</picture>

**What a tall spike means.** Read height as "handle with care". A symbol is taller when more code depends on it and when it changes often. A symbol that others use but no test covers is taller again. Shared utilities, such as loggers, are shorter, so they do not hide the code that matters.

Select a symbol to light up its links. In the panel, you can show, hide or focus on a package. You can also colour the map by package or by kind.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-selected-dark.png">
  <img src="assets/images/explorer-selected-light.png" alt="One selected symbol and its links">
</picture>

## Data: who reads and writes each table?

Writers are on the left. Stores are in the middle. Readers are on the right. **No writer found** and **No reader found** tell you that CodeGraph saw only one side.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-data-dark.png">
  <img src="assets/images/explorer-data-light.png" alt="Tables and events in the sample app">
</picture>

## Product: is every feature designed, built and tested?

Each row is a feature from your [product file](configuration.md#features). A warning such as **No design** or **No tests** shows a gap. Select **Play flow** next to a control to follow it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-product-dark.png">
  <img src="assets/images/explorer-product-light.png" alt="One feature with its design, code, test and ticket">
</picture>

## Health: where is this codebase fragile?

This view shows import cycles, large files and untested code. The most used untested code comes first, because a mistake there travels furthest.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-health-dark.png">
  <img src="assets/images/explorer-health-light.png" alt="Health of the CodeGraph repository">
</picture>

## Changes: what did this work do to the structure?

Choose a snapshot, or type a git ref such as `HEAD~1`. Select **Show on the map** to see the new links in place. To make a snapshot, run `codegraph snapshot <name>`.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-changes-dark.png">
  <img src="assets/images/explorer-changes-light.png" alt="Three links added">
</picture>

## Links, Flow and Impact: views of one symbol

Select a symbol first. Then use these views.

**Links** shows what uses the symbol on the left and what it uses on the right.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-links-dark.png">
  <img src="assets/images/explorer-links-light.png" alt="Links for detect_file_cycles">
</picture>

**Flow** plays what happens when the code runs, one step at a time.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-flow-dark.png">
  <img src="assets/images/explorer-flow-light.png" alt="Flow for Pay Now">
</picture>

**Impact** puts the symbol in the centre. Each ring is one step further away. Set **How far to look** from 1 to 5. **Copy test names** gives you the list of tests to run.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-impact-dark.png">
  <img src="assets/images/explorer-impact-light.png" alt="Impact for detect_file_cycles">
</picture>

## Hand a symbol to your agent

Select a symbol and go to **Hand this to your coding agent** at the end of the panel. **Copy agent command** copies a command that returns the callers, the tests and the notes.

## Notes and agent knowledge

The **Notes** tab holds notes from people and facts that agents recorded. You can approve or dismiss each agent fact. CodeGraph marks a fact as stale when the code that it describes changes.

## Keyboard and pointer

| Key or action | What it does |
| --- | --- |
| <kbd>⌘K</kbd> or <kbd>/</kbd> | Find anything |
| <kbd>1</kbd> to <kbd>8</kbd> | Switch view |
| <kbd>?</kbd> | Show all shortcuts |
| <kbd>Esc</kbd> | Clear the selection |

These keys work when the map has the focus. Click the map first.

| Key or action | What it does |
| --- | --- |
| <kbd>R</kbd> <kbd>W</kbd> <kbd>T</kbd> | Show Ring, Web or Tree |
| <kbd>←</kbd> <kbd>↑</kbd> <kbd>↓</kbd> <kbd>→</kbd> | Move between symbols |
| <kbd>+</kbd> <kbd>−</kbd> <kbd>0</kbd> | Zoom in, zoom out, see the whole map |
| Drag | Move the map, turn the tree, or pull a symbol |
| Scroll | Zoom toward the pointer |

## Share what you see

- The address in your browser holds the view and the symbol. Copy it to reopen the same place.
- **Export → Offline HTML** saves one file that works without CodeGraph.
- **Export → Map PNG** saves the map as an image.

## More than one repository

Open the repository menu at the top left. It lists the other repositories that you have indexed on this computer. Select one to switch to it.
