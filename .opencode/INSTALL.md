# Revayat Novel 3.8.0 for OpenCode

Use the standalone Agent Skills loader in OpenCode. Add the seven folders under
`skills/` to the skill search path, retaining their names and relative assets.
Install the signed native executable on PATH and run `revayat-novel doctor`.
Open a new session and check that `revayat-novel`, `persian`,
`persian-writing`, `avoid-ai-writing`, and `ux-writing` resolve before opening a book.
No startup hook or background process is required. To uninstall, remove only
the search path or the copies you added.
