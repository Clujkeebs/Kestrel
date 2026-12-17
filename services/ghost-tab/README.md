# services/ghost-tab

Reserved. Ghost-Tabs shipped in Rust instead of a Node worker so installed apps need no extra runtime:
`crates/kestrel-core/src/cdp.rs` (DevTools client for the installed Chrome/Edge/Chromium/Brave) and
`crates/kestrel-core/src/ghost.rs` (URL policy, recipes, runner, Peek frames).
