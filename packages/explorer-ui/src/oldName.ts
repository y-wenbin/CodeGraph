/** What still carries the name that The Cartographer had before 0.3.0. */

/** The folder of a project that was indexed back then. It stays in use. */
export const OLD_PROJECT_DIR = ".codegraph";

/** Moves the settings that a browser kept under the old name to their new keys. A newer choice wins. */
export function carryOverSettings(kept: Storage) {
  for (const name of ["theme", "recent", "layout", "colour", "map-panel"]) {
    const old = kept.getItem(`codegraph.${name}`);
    if (old === null) continue;
    if (kept.getItem(`cartographer.${name}`) === null) kept.setItem(`cartographer.${name}`, old);
    kept.removeItem(`codegraph.${name}`);
  }
}
