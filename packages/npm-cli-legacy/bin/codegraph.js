#!/usr/bin/env node
"use strict";

// On stderr, because an MCP client reads stdout
console.error("[codegraph] CodeGraph is now The Cartographer. Use `npx -y @y-wenbin/the-cartographer` or `the-cartographer` instead.");
require("@y-wenbin/the-cartographer/bin/the-cartographer.js").main();
