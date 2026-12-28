# Explorer guide

The Explorer is the visual side of The Cartographer. It is built into `the-cartographer`, so there is nothing more to install.

```sh
the-cartographer serve
```

Open <http://127.0.0.1:7420>. The page updates when you save a file. The word **Live** at the top shows that it is connected.

## Start: what do you want to know?

The Explorer opens on **Start**, with three questions:

<table>
<tr>
<th width="500" align="left">Question</th>
<th width="700" align="left">Where it takes you</th>
</tr>
<tr>
<td><b>What does this feature do?</b></td>
<td>Choose a button, a screen or a function. <a href="#flow">Flow</a> then follows it step by step.</td>
</tr>
<tr>
<td><b>What breaks if I change this?</b></td>
<td>Choose what you want to change. <a href="#impact">Impact</a> then shows what depends on it, and the tests to run.</td>
</tr>
<tr>
<td><b>What changed in this branch?</b></td>
<td><a href="#changes-what-did-this-work-do-to-the-structure">Changes</a> compares it with a branch, a snapshot or the commit before.</td>
</tr>
</table>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-start-dark.png">
  <img src="assets/images/explorer-start-light.png" alt="The Start page asks what you want to know and shows three cards: what a feature does, what breaks if you change something, and what changed in this branch">
</picture>

To browse instead, select **See all … symbols on the map**. **Start** is the first item on the left, so you can always come back.

Flow, Impact and Changes begin with one sentence that gives the result. It also says when the result is not the whole picture, for example when more code lies beyond the depth you chose, or when some links are guesses.

## Find anything

Press <kbd>⌘K</kbd> (or <kbd>Ctrl K</kbd>) and type a symbol, a button, a ticket or a view.

- <kbd>↵</kbd> opens the result.
- <kbd>⌘ ↵</kbd> opens its impact.

The list shows the best 12 symbols. When more match, a line below it says how many.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-search-dark.png">
  <img src="assets/images/explorer-search-light.png" alt="Searching for cycles lists matching files, functions and a feature, each with its path">
</picture>

## Map: how is this codebase put together?

Every symbol is on the map. The three layouts answer different questions.

<table>
<tr>
<th width="300" align="left">Layout</th>
<th width="600" align="left">Use it to see</th>
<th width="300" align="left">How to read it</th>
</tr>
<tr>
<td><b>Ring</b></td>
<td>What depends on what</td>
<td>Each spike is a symbol. Threads join files that use each other.</td>
</tr>
<tr>
<td><b>Web</b></td>
<td>What belongs together</td>
<td>Symbols that use each other sit close together.</td>
</tr>
<tr>
<td><b>Tree</b></td>
<td>What rests on what</td>
<td>Each layer uses the layers below it.</td>
</tr>
</table>

![The map changes from Ring to Web to Tree and back](assets/gifs/map.gif)

The Ring layout:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-ring-dark.png">
  <img src="assets/images/explorer-ring-light.png" alt="The Ring layout showing every symbol around the circle and threads between files">
</picture>

The Web layout:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-web-dark.png">
  <img src="assets/images/explorer-web-light.png" alt="The Web layout, with linked symbols drawn close together in one coloured cluster per package">
</picture>

The Tree layout:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-tree-dark.png">
  <img src="assets/images/explorer-tree-light.png" alt="The Tree layout, with symbols stacked in numbered layers above the ones they need">
</picture>

**What a tall spike means.** Read height as "handle with care". A symbol is taller when more code depends on it and when it changes often. A symbol that others use but no test calls directly is taller again. Shared utilities, such as loggers, are shorter, so they do not hide the code that matters.

Select a symbol to light up its links. In the panel, you can show, hide or focus on a package. You can also colour the map by package or by kind.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-selected-dark.png">
  <img src="assets/images/explorer-selected-light.png" alt="The Ring with detect_file_cycles selected: its links are highlighted, and a panel lists what calls it, tests it and is called by it">
</picture>

## Data: who reads and writes each table?

Writers are on the left. Stores are in the middle. Readers are on the right. **No writer found** and **No reader found** tell you that The Cartographer saw only one side.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-data-dark.png">
  <img src="assets/images/explorer-data-light.png" alt="The Data view of the sample app: saveOrderRecord reads the inventory table, writes the orders table and publishes order.created">
</picture>

## Product: is every feature designed, built and tested?

Each row is a feature from your [product file](configuration.md#features). A warning such as **No design** or **No tests** shows a gap. Select **Play flow** next to a control to follow it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-product-dark.png">
  <img src="assets/images/explorer-product-light.png" alt="The Product view of the sample app: the Express Checkout feature with its design, interface parts, code, test and ticket">
</picture>

## Health: where is this codebase fragile?

This view shows import cycles, large files and code without a direct test. The most used code comes first, because a mistake there travels furthest. A test can still reach that code through other code. [Impact](#impact) shows those tests.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-health-dark.png">
  <img src="assets/images/explorer-health-light.png" alt="The Health view of this project's own repository, with its import cycles, code without a direct test, and largest files">
</picture>

## Changes: what did this work do to the structure?

Choose a branch or a snapshot, or type a git ref such as `HEAD~1` and select **Diff ref**. The address keeps your choice, so you can share it. Select **Show on the map** to see the new links in place. To make a snapshot, run `the-cartographer snapshot <name>`.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-changes-dark.png">
  <img src="assets/images/explorer-changes-light.png" alt="The Changes view compared with main: three links added, including saveDraft writes orders, and none removed">
</picture>

## Links, Flow and Impact: views of one symbol

Each of these views needs a symbol. If you have not selected one, it asks you to choose. If the address names a symbol that is not in the graph, it shows the closest names.

### Links

Links shows what uses the symbol on the left and what it uses on the right.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-links-dark.png">
  <img src="assets/images/explorer-links-light.png" alt="The Links view for detect_file_cycles, with four callers on the left and the two functions it calls on the right">
</picture>

### Flow

Flow plays what happens when the code runs, one step at a time. It shows the first 60 steps.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-flow-dark.png">
  <img src="assets/images/explorer-flow-light.png" alt="The Flow view for Pay Now, from the button through POST /api/orders to the order.created event and the inventory and orders tables">
</picture>

### Impact

Impact puts the symbol in the centre. Each ring is one step further away. Set **How far to look** from 1 to 5. Tests are searched further than that, so each test shows how many steps away it is, and **Copy test names** gives you the list to run.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-impact-dark.png">
  <img src="assets/images/explorer-impact-light.png" alt="The Impact view for detect_file_cycles: 9 dependent symbols in 6 modules, and the 78 tests that reach it">
</picture>

## Hand a symbol to your agent

Select a symbol and go to **Hand this to your coding agent** at the end of the panel. **Copy agent command** copies a command that returns the callers, the tests and the notes.

## Notes and agent knowledge

The **Notes** tab holds notes from people and facts that agents recorded. A fact can say why something is the way it is, what was rejected, what happens if someone ignores it, and where that comes from.

You can approve or dismiss each fact. **Dismiss** deletes it. When the code that a fact describes changes, it gets the mark **Stale**. Notes from people have no such mark.

## Keyboard and pointer

<table>
<tr>
<th width="400" align="left">Key or action</th>
<th width="800" align="left">What it does</th>
</tr>
<tr>
<td><kbd>⌘K</kbd> or <kbd>/</kbd></td>
<td>Find anything</td>
</tr>
<tr>
<td><kbd>1</kbd> to <kbd>8</kbd></td>
<td>Open Map, Data, Product, Health, Changes, Links, Flow or Impact</td>
</tr>
<tr>
<td><kbd>?</kbd></td>
<td>Show all shortcuts</td>
</tr>
<tr>
<td><kbd>Esc</kbd></td>
<td>Clear the selection</td>
</tr>
</table>

These keys work when the map has the focus. Click the map first.

<table>
<tr>
<th width="400" align="left">Key or action</th>
<th width="800" align="left">What it does</th>
</tr>
<tr>
<td><kbd>R</kbd> <kbd>W</kbd> <kbd>T</kbd></td>
<td>Show Ring, Web or Tree</td>
</tr>
<tr>
<td><kbd>←</kbd> <kbd>↑</kbd> <kbd>↓</kbd> <kbd>→</kbd></td>
<td>Move between symbols</td>
</tr>
<tr>
<td><kbd>+</kbd> <kbd>−</kbd> <kbd>0</kbd></td>
<td>Zoom in, zoom out, see the whole map</td>
</tr>
<tr>
<td>Drag</td>
<td>Move the map, turn the tree, or pull a symbol</td>
</tr>
<tr>
<td>Scroll</td>
<td>Zoom toward the pointer</td>
</tr>
</table>

## Share what you see

- The address in your browser holds the view and the symbol. Copy it to reopen the same place.
- **Export → Offline HTML** saves one file that works without The Cartographer. It can have [fewer symbols and links](cli-reference.md#export) than the Explorer, and says how many it leaves out.
- **Export → Map PNG** saves the map as an image.

## More than one repository

Open the repository menu at the top left. It lists the other repositories that you have indexed on this computer. Select one to switch to it. You then see its **Start** page.
