# wai design system

The look of wai: macOS Tahoe, Liquid Glass, system blue. Read this before you build or change any UI. The values here were checked against the code; when code and doc disagree, the code wins and this file needs a fix.

The design source was a set of mockups that are not in the repo. This file and the code stand on their own.

## Principles

1. **Orange is for a session that needs the user.** The rail's Sessions badge, Needs You rows, needs-you toasts. Nothing else is orange (`brasa`, text `brasa_text`).
2. **Red means failed.** Failed turns, failed items, invalid fields. A stopped extension is grey, not red. A destructive button is grey with a red label, never a red fill.
3. **Yellow warns.** A warning that waits on nothing: file changed on disk, sign-in needed, limit hit (`ambar`, theme `warning`).
4. **One blue button per view.** One filled `boreal` primary button per sheet, dialog or form: the action Return triggers. Everything else is plain or glass.
5. **Glass is chrome only.** Rail, sidebar, inspector, toolbar capsules, menus, toasts. Transcript, editor, sheets and fields are opaque. gpui has no backdrop blur: "glass" is the translucent `glass` colour plus a hairline border.
6. **Sentence case, no tracked caps.** Two weights: regular and semibold. No uppercase labels, no letter spacing (gpui has none).
7. **No decorative status dots.** A status is a word, an icon with a meaning, or a count. A dot that only says "something is here" is noise.
8. **Concentric corners, capsule controls.** Panel 16, card 10, row 8, item 6. Buttons, chips and badges are capsules (`rounded_full`). Text fields stay at 8.

## Colour roles

Never write a literal colour in a component. Read it from the palette (`aurora::tinta(cx)`, `Palette::global(cx).field`) or from the gpui theme (`cx.theme().ring`). Both come from `crates/wai/assets/theme/aurora.json`, which has a dark and a light theme (`wai Aurora`, `wai Aurora Light`). The names are Portuguese for historical reasons; keep them.

The palette is `Palette` in `crates/wai/src/appearance/colors.rs`, built by `appearance::apply` from the theme's `"wai"` object. Each field has a free function in `crates/wai/src/aurora.rs` with the same name (`aurora::noite(cx)`), except the control colours, which live in `crates/wai/src/campo.rs` (`campo::recessed`, `glass`, `glass_hover`, `dim`).

| Role | Palette field (theme key) | Dark | Light |
|---|---|---|---|
| Window and content ground | `noite` | #1e1e1f | #fdfdfe |
| Popovers, dialogs, menus | `noite_2` | #292a2c | #fdfeff |
| Accent, primary button, focus | `boreal` (`lilas` is the same blue) | #0070ea | #0070ea |
| Text on the accent | `on_boreal` | #fbfeff | #fbfeff |
| Accent as text, links, rail glyph | `ceu` | #60b0ff | #0062d8 |
| Needs you (signal) | `brasa` | #ff9d36 | #e96500 |
| Needs-you text, badge text | `brasa_text` | #ffb567 | #993e00 |
| Warn | `ambar` | #f0c543 | #e0a61e |
| Failed | `erro` | #ff655a | #db2c2b |
| Done | `ok` | #44d070 | #009342 |
| Text, secondary, muted, faint | `tinta`, `tinta_2`, `nevoa`, `nevoa_2` | #eeeeef, #d0d1d2, #b0b1b4, #797a7d | #1a1b1c, #3c3d3f, #5b5c5f, #858689 |
| Fill, fill hover (chips, hover) | `vidro`, `vidro_forte` | #363738, #404143 | #e8e9eb, #dee0e2 |
| Hairline, strong hairline | `borda`, `borda_forte` | #353536, #4c4d4f | #dfdfe1, #c6c7c9 |
| Sidebar, rail, inspector | `glass` | #292a2cdb | #eeeff2db |
| Card fill | `card_fill` | #1e1e1f | #fdfdfe |
| Inputs, logs (below the surface) | `control_recessed` (`control.recessed`) | #272829 | #f2f2f4 |
| Default button, loose rows | `control_glass`, `control_glass_hover` | #323335c7, #404143 | #f9fafbc7, #dee0e2 |
| Table headers, placeholders | `control_dim` (`control.dim`) | #b0b1b4 | #5b5c5f |
| Selected row | theme `list.active.background` (`theme.list_active`) | #3c3d3f | #dddee1 |
| Hovered row | theme `list.hover.background` (`theme.list_hover`) | #363738 | #e8e9eb |
| Focus ring | theme `ring` (`theme.ring`) | #59a0f9 | #3a85ea |
| Danger button label | theme `button.danger.foreground` | #ff655a | #db2c2b |

`ambar_text` is the yellow text on a warning fill (`#815c0a` light, `#f6d476` dark; falls back to `warning`). `shadow` is the ink of a panel shadow (`aurora::shadow`). `lilas`, `magenta`, `mark_orange`, `backdrop.*` and `backdrop.glow_*` are gone: a theme file that still sets them is ignored.

**Fallbacks.** An imported Zed theme or a user theme may lack any `"wai"` key. `Palette::from` then derives it from the theme's base colours: `noite` from `background`, `boreal` and `lilas` from `primary`, `ceu` from `info`, `brasa` and `ambar` from `warning`, `erro` from `danger`, `ok` from `success`, `tinta` from `foreground`, `nevoa` from `muted.foreground`, `vidro` and `vidro_forte` as 5.5% and 9% of `foreground`, `borda` from `border`, `glass` from `background` (opaque), `on_boreal` from `primary.foreground`. A value that does not parse is reported and derived too. Because of this, a component must work when `brasa` equals `ambar` or `glass` is opaque: never tell states apart by colour alone, add a word or an icon.

No helper branches on `theme.is_dark()` for a colour any more; `aurora::tab`, `card`, `pill`, `badge` and `soon` paint palette roles. New code must not branch either; use a role that both themes define. (`campo::halo` and `campo::tint` still pick an alpha by mode.)

## Type

Families are settings, not constants. `appearance/mod.rs` builds `FontDefaults` from the system fonts; `crates/wai/src/appearance/fonts.rs` reads them from the `Fonts` global.

- UI text: `fonts::ui(cx, base)`. Chat transcript and prompt: `fonts::chat(cx, base)`, family `fonts::chat_family(cx)`. Editor, mono labels, paths: `fonts::editor(cx, base)`, family `fonts::editor_family(cx)`. Chat code and diffs: `fonts::chat_code(cx, base)`, `fonts::chat_code_family(cx)`. Terminal: `fonts::terminal(cx)`. Editor, terminal and chat code default to 12 px (`EDITOR_SIZE`); the editor gutter's numbers follow the code size (gpui-base has no separate gutter size).
- `base` is the size in px at the default font size of that area (UI 16, editor 12, chat 13). The helper scales it with the user's setting, to the nearest half pixel. Never pass a scaled size in.
- No bundled fonts. The UI face is gpui's `.SystemUIFont` (San Francisco on macOS). The mono face is SF Mono when the machine has it installed (`appearance::mono_default`), else the theme default (Menlo). A family set in settings overrides both.

The ramp is DESIGN.md's: caption 11, footnote 12, body 13, prose 14, title3 15, title2 17, title1 22. `fonts::ui`, `chat`, `editor` and `chat_code` literals are only these values; two weights only (`NORMAL`, `SEMIBOLD`; no `MEDIUM` or `BOLD`, except the terminal's ANSI bold). As written in code (`fonts::ui(cx, N)`), all regular unless noted:

| Use | Base px | Weight |
|---|---|---|
| Panel title, toolbar title (`panel_title`, `render_top_bar`) | 15 | semibold |
| Chat prose | 14 (chat) | regular |
| Body: rows, buttons, menus, fields | 12 to 13 (`campo::button` 12 semibold; `two_line_row` 13) | regular |
| Footnote: status bar, chips, badges | 11 to 12 (`text_xs`, `aurora::badge` 11) | regular or semibold |
| Rail label | 11 | semibold when selected |
| Tag, rail count | 11 (`campo::badge`, rail badge) | semibold |

Use the closest row above. Use `FontWeight::SEMIBOLD` for emphasis. `campo::badge` is medium, `campo::label` is semibold sentence case.

## Spacing, radii, sizes

Almost none of these are constants. They are literals in each file. Use the canonical values; do not invent new ones.

- **Spacing scale:** 2, 4, 8, 12, 16, 24 px. Row padding 4 x 8. Panel section padding 12 to 16. Related controls 8 apart. gpui helpers `gap_1`, `gap_2`, `p_1` are 4 and 8.
- **Radii:** panel 16 (`aurora::card`, literal `px(16.)`), card 10 (`campo::loose_row` uses 9, `ext_panel` alerts 10), row 8 (`render_rail` item, `campo::RADIUS`), session row 8 (`two_line_row`), item 6 (`aurora::badge`, `campo::badge`). Controls: `rounded_full`.

| Size | Value | Where |
|---|---|---|
| Rail width | 72 px, its 1 px right border included | `sidebar::RAIL_WIDTH` (const) |
| Rail item | 50 px tall, radius 8, 2 px gap, 20 px icon, 11 px label (600 when selected), badge 15 px with a 10 px figure at top 2 / right 9, divider 1 px with 4 px / 12 px margins | `render_rail` (literals) |
| Top row (traffic-light gap, sidebar header) | 44 px | `sidebar::TOP_ROW` (const) |
| Toolbar | 48 px: with the 4 px inset above and the cards' 4 px below, the mockup's 56 | `topbar::TOOLBAR_H` (const) |
| Sidebar content width | 264 px (shell = 72 + 264 + 2 border + 8 inset) | `SIDEBAR_WIDTH` in `crates/wai/src/workspace.rs` (const) |
| Inspector width | 264 px, same const | `SIDEBAR_WIDTH`, fixed panel `agents-panel` |
| Status bar height | 28 px, items 24 px pills; in the stage column, ending at the window edge | literal in `render_bottom_bar`, `crates/wai/src/bars.rs` |
| Control height | 28 px | `campo::H` (const); also `sidebar::ROW_HEIGHT` 28 |
| Chip | 26 px | literal in `aurora::pill` |
| Toolbar capsule | 38 px tall, 2 px padding, 34 px round buttons with a 16 px glyph | `topbar::capsule`, `topbar::tb_button` |
| Composer capsule | radius 20, `noite_2`, hairline (no focus ring), chips 24 px, send button 32 px | `render_prompt`, `chat/composer.rs` |
| Panel gap (inset around cards) | 4 px (`p_1`) | `Workspace::render` |

## Components

Use a helper before you write styling. Colours in these helpers come from the palette or the theme.

- **Glass panel:** `aurora::card(focused, cx).bg(aurora::glass(cx))` in `crates/wai/src/aurora.rs`. Radius 16, hairline border, clips its content. Plain `aurora::card(false, cx)` is the opaque content card. `aurora::card_bar` is a card's header strip.
- **Toolbar capsule:** `topbar::capsule(cx)`: 38 px, fully rounded, `campo::glass` fill, hairline and a soft shadow. The button capsules use it. `topbar::tb_button` is its 34 px round icon button (`ceu` when pressed). The right side is one capsule with terminal, search (opens the palette) and the inspector toggle (only while Agents is the inspector); extension items sit before it in their own capsule (`topbar-items`).
- **Shell container:** one glass `aurora::card` holds the rail, a hairline (the rail's right border, `borda`) and the sidebar's content (`Workspace::render`, `on_glass` with `h_flex`). Same top, bottom, radius and shadow for both halves. With the sidebar hidden it is the rail alone (82 px). The traffic lights are placed by `app.rs` (`traffic_light_position`) over the rail's top row.
- **Sidebar foot:** `Workspace::render_foot` (Sessions, History, Files and Search): `New Session`, the template menu button (`sidebar-templates`) and, at the right, the `sidebar-more` menu (New Group, New Work Area, Collapse All), under a hairline (the mockup's `.side-foot`). The Hide Sidebar button (`sidebar-hide`, 30 px, `panel-left`) sits at the right of the title row of the same four views; their titles are `side_title`, which leaves it room.
- **Rail item:** the `item` closure in `Workspace::render_rail`, `crates/wai/src/sidebar.rs`: icon over label, selected = `theme.list_active` fill and `ceu` glyph, `focus_visible` ring, `tab_index(0)`, tooltip.
- **Sidebar row:** `two_line_row(active, grouped, cx)` in `sidebar.rs` (the mockup's `.srow`: 44 px min, radius 8, 4 x 8 padding, 18 px glyph, title 13 over subtitle 11, `meta` = time over agent at the right). Hover buttons (`hover_chip`, `chip_button`) replace the meta column. A needs-you row's title is semibold and its subtitle `brasa_text`. A running turn's time reads `0:42` (`clock_age`). Sections: `section_header` (chevron, 12 px 600 `nevoa` name, count at the right), folded state kept per key in `AppState::folded_sections` (`needs`, `working`, `done`, `drafts`, `areas`, and the History days `h-today`, `h-yesterday`, `h-week`, `h-earlier`). Work Areas and Groups is the last section; the filter field shows on Open only after ⌘K or while it holds text.
- **Motion:** `crate::motion`. `motion::reduced()` reads macOS "Reduce motion" (objc FFI, no dependency; false elsewhere); skip every transition when it is true. `motion::FADE` (180 ms) is the transition length: opacity or transform only. A spinner (`gpui_kit::component::spinner::Spinner`) always turns. The rail's selection fill fades in (`render_rail`).
- **Segmented control:** `Workspace::segmented(history, cx)` in `sidebar.rs`: `vidro` track, the shown side `noite_2` (the mockup's `paper-3`), semibold, no border. Open | History under the `Sessions` title (History keeps that title); the rail's Sessions item is selected on both.
- **Session state glyph:** `status_glyph(state, done, cx)` in `sidebar.rs`, 18 px as the mockup's `.st`: a spinner (working), a hand on a `brasa` disc, a check on an `ok` disc, a cross on an `erro` disc, a bare `borda_forte` ring (not run); `draft_glyph` is the ring with a pencil.
- **Buttons:** default `campo::button(b, cx)` (28 px, glass). Primary `campo::primary(b, cx)`, once per view. Icon only `campo::icon(b)`. Destructive: `campo::danger(b, cx)`: grey like the default button, red label (the theme's `button.danger.*` backgrounds equal `button.*`). Custom fill: `aurora::filled(button, fill, hover, text, cx)`.
- **Badges, counters:** `aurora::badge(text, cx)` for a neutral label, `campo::badge(text, tone, cx)` for a toned one, `aurora::pill` for a chip, `aurora::soon(cx)` for "Coming soon". The rail count is a literal in `render_rail` (`sessions-badge`: `brasa` fill, `on_boreal` text).
- **Toasts:** `campo::toast::{needs_you, warn, fail, done, info}(title, cx)` return a `Notification` with a tone icon and a semibold title; chain `.message(detail)`, `.action(..)` (a button at the right) and `.autohide(false)` for failures. They sit bottom right above the status bar, 340 px (`app::init` sets the placement), so the update toast never covers the inspector's top. Orange (`needs_you`) is only for a session; Settings, which covers the rail's badge, raises one when a session needs the user. Several stack collapsed until hovered. Inline alerts in extension panels: `Node::Alert` in `crates/wai/src/ext_panel.rs`, tinted by `campo::tint(tone, cx)`.
- **Alerts and sheets:** `campo::alert(dialog, icon, title, body, cx)` is the macOS alert (300 px, centred, `alert_tile`, no close button) with `campo::alert_actions([...], cx)`: one column of full-width buttons, the blue default first (`campo::primary`), destructive `campo::danger`, Cancel last. `campo::sheet(dialog, icon, title, cx)` is the 420 px form sheet (blue tile, title in a row); its `DialogFooter` ends with Cancel then the one primary. Used by every confirm, Save changes, Revert, Open elsewhere, Clone, the extension consent and index/git-url forms, Uninstall.
- **Empty and error states:** `campo::empty(icon, title, body, actions, cx)`: 36 px glyph, 15 px title, 12 px line, buttons. The empty pane ("No session open", agent signed out or failed to start) uses it; `body` is any element (the not-installed card sets the program in mono). The lone empty pane's × shows on hover only (it closes the main area).
- **Inputs:** gpui-kit `Input::new(&state)` and `Select`, wrapped with `campo::field(el, focused, cx)` (28 px, recessed, 8 radius, hairline; the halo is `campo::halo`). Pass `focused = false` for gpui-kit inputs: they draw the ring from the theme.
- **Menus:** gpui-kit `PopupMenu`, `PopupMenuItem` and `.dropdown_menu(...)`; context menus via `ContextMenuExt`. Examples: `sidebar.rs` (row menus) and `ext_panel.rs` (`Node::Menu`). They take `noite_2` and the theme. A session row's menu (and the snooze banner's Change… menu) highlights its item `boreal` with `on_boreal` text and icon: `sidebar::track_menu` (called from the menu builder) lends the theme's `accent` and `accent_foreground` (`palette::blue_rows`) and the menu fill `tokens.accent` (`palette::blue_menu`) while the menu is open, and `restore_accent` gives them back from `Workspace::render` once the menu's `DismissEvent` clears `OpenMenu`. While it is open its row also carries a `boreal` outline (`open-outline`: 2 px border, radius 8).
- **Sheets, dialogs:** `window.open_dialog(cx, |dialog, window, cx| ...)` with `DialogFooter`. Example with a confirm button: `ext_panel.rs` near line 529, and `extensions_view.rs`. The dialog has one primary button.
- **Permission sheet:** `permission::frame(title, subtitle, icon, cx)` is the sheet (`noite_2`, radius 16, `shadow-sheet` as a 0.5 px outline plus a 40 px blur, 32 px `brasa` tile with an 18 px icon); `permission::card` titles a request with diffs "{agent} wants to edit N files" over the agent's own title (a `file-pen` tile, else the bell) and adds the diff (`DiffView::render`: `ground` fill, no border, file row with `+N -N` and the `Pager` "N of M", rows with a 44 px line number, a sign and the text, tinted `ok`/`erro`, hunk headers as a gap). Actions: Reject Always left, the hint centred, then Reject, Allow Always, Allow Once (the one `campo::primary`), all grey capsules; the labels are the agent's. Keys 1 to 4 and Return/Esc still answer (hint text on the top card). The sheet floats over the transcript in a stack that has room for its shadow. The question card reuses `frame`.
- **Transcript:** flat, no turn card. `step_line` (activity line: muted, `tinta` on hover), `output_box` (recessed tool result), `boxed_line`, `user_bubble` (`vidro`). All palette roles, no `is_dark`.
- **Composer:** one capsule (`prompt-box`): the strip of chips (`composer::strip`, `strip_label`: folder, branch, agent as `vidro` capsules), the field, then the bar (attach, mode, context, model and effort chips, stop, send). The waiting line (`turn-status`) shows the word, the time, then "Esc to stop" at the right. The draft (`chat/draft.rs`) puts its pickers above the composer as four labelled capsules (`draft-strip`: Folder, Workspace, Branch, Agent, each a 28 px `vidro` capsule with a muted label, the `Select`, and a "Not installed" tag on the agent); only attach, mode, model and send stay in its bar. The placeholder is "Steer {agent}, or type / for commands and @ for files".
- **Capsule tab:** `aurora::capsule_tab(active, cx)`: 26 px, `vidro` fill when selected, `list_hover` under the pointer. Editor tabs (`editor/pane.rs`) and terminal tabs (`terminals.rs`, on the terminal's own colours).
- **Key cap:** `campo::keycap(text, cx)`: 18 px box, `vidro` fill, hairline. The palette footer ("Return to run").
- **Editor:** `FileEditor::crumbs` (path under the project, then `Ln N, Col M`, UTF-8 and the language), the notice strips `banner(warn, cx)` in `editor/pane.rs` (neutral `vidro`, or `ambar` at 16% for "Changed on disk" with Reload, Close and the one primary Keep mine; text is `ambar_text`; the icon is a 16 px `file-exclamation-point` in `ambar_text`). No indent guides. The gutter is the theme's `editor.gutter.background` (the card fill). Syntax colours are the theme's `syntax` object.
- **File icons:** `files::file_icon(name)`: Lucide `File`, `FileCode`, `FileText`, `FileCog`, `FileBraces`, muted; folders `Folder` / `FolderOpen` in `ceu`. Used by the Files tree and the Search results.
- **Search:** capsule field (`campo::field` + `rounded_full`) with the Aa and .* toggles inside; results grouped by file (name, folder, count capsule), one ellipsized line per hit, the match `boreal` at 22%.
- **Command palette:** a gpui-kit `Command` in a 680 px dialog (`glass`, radius 16). Its own search row is off: the capsule field is an `Input` in the command's header and `palette::filter` keeps the rows whose label holds the text. The selected row is `boreal`: `palette::blue_rows` lends the theme's `accent` while the dialog is open (`restore_accent`, called from `Workspace::render`, gives it back). Each row draws its icon, label and shortcut; the footer is key caps.
- **Session pane controls:** the drag grip (`session-title`), usage and cost chips and close float over the pane's top edge and show on pane hover (`chat/render.rs` `render_header`). The title is only in the toolbar.
- **Settings:** a full-window view (`Workspace::settings_view`, drawn in place of the rail, sidebar, panes and inspector; the status bar stays). `settings_view.rs`: a glass nav card (traffic-light gap, search capsule, sections with `campo::tile` icon tiles, selected = `boreal` fill) and an opaque card with the toolbar (Back capsule `settings-close`, page title, "Esc closes settings") over a `control_recessed` page with inset groups (`card`: `noite_2`, radius 10; `titled` adds the heading and help text). Esc and Back emit `SettingsEvent::Close`; New session and Filter close it too. Rows are `setting` (label + hint left, control right). The search is global: the nav lists only pages with matches and their counts, the pane stacks the matching rows per page, `campo::marked` marks hits. The extensions manager is its Extensions page.
- **Segmented control:** `campo::segmented(options, on_pick, cx)`: `vidro` track, chosen capsule `noite` with a `borda_forte` hairline. Settings Mode and Processing.
- **Status line:** `campo::status(tone, busy, text, cx)`: toned icon (check `ok`, alert `ambar`, cross `erro`, dashed circle, spinner while busy) and `tinta_2` words. No dots.
- **Tile colours:** `Palette` keys `tile.grey`, `tile.purple`, `tile.teal`, `tile.pink`, `tile.indigo` (blue, orange and green reuse `boreal`, `brasa`, `ok`); glyph is `noite`.
- **Resize handles:** `aurora::handle()`: draws nothing at rest, a `drag_border` line while dragged.
- **Bottom-bar item:** `bars::bottom_item(id, &status, icon, clickable, cx)`; extension items go through `bars::ext_item`.
- **Review diff** (`review.rs`, `item`): the Review pane (`ReviewPane`, opened beside the session) lists one card per changed file on `terminal_view::ground`, radius 10, 16 px side padding and 12 px between cards. The pane is a header (13 px semibold `tinta` "Review", ghost close button), a segmented track of three tabs (`vidro` track, the chosen tab `noite_2`, semibold `tinta`, the others `nevoa`, 22 px, fully rounded, a disabled tab at 50% with a tooltip), the list, and the footer. The file header row is mono 12 px: path in `tinta`, then `+N` in `ok` and `−N` in `erro`, a `borda` rule under it. A diff row is 20 px, mono 12 px: a 44 px right-aligned line number in `nevoa`, an 18 px sign, the text; added rows are tinted `ok` at 16%, removed rows `erro` at 14%, context rows are `tinta_2`; a gap is a `nevoa` ellipsis. States: hovering an eligible row (not a removed row, not an unnumbered one) draws a 16 px `boreal` disc with an 11 px `on_boreal` "+" in the gutter; dragging over line numbers or an open box tints the range `boreal` at 20%. Notices ("5 more files not shown", "Open the whole file") are 12 px `nevoa`, the open link `ceu`; empty, loading and error notes are 13 px `nevoa`.
- **Comment box** (`review.rs`, `comment_box`): opens under the last line of the range, indented 62 px past the gutter. A multiline `Textarea`, then a row with the hint at the left (12 px `nevoa`: "⌘↩ adds it", "⌘↩ saves it" when editing) and at the right a default `Cancel` and the primary `Add Comment` (`Save` when editing), disabled while the text is blank. Esc closes it. States: new, editing a card.
- **Comment card** (`review.rs`, `card`): a saved comment under its range, indented 62 px, radius 8, `borda` hairline on `noite`, 13 px chat text. The top row is "You" (semibold `tinta`), the range words ("Line 16", "Lines 58 to 60") in `nevoa`, and at the right the ghost xsmall `Pencil` (Edit Comment) and `Trash` (Delete Comment) buttons; the text is `tinta`, wrapping. A comment on a file that is not in the diff sits under the semibold "Not in this diff" heading, outside a file card.
- **Review footer** (`review.rs`, `footer`): shown while the session has comments; a `borda` top rule, 16 px by 12 px padding. At the left "N comments, sent as one message" (12 px `nevoa`), at the right a default `Discard` (asks first) and the primary `Send N Comments to <agent>`; Send is disabled while the session cannot take a message.

## Layout

Window anatomy, left to right and top to bottom:

```
| rail 72 | sidebar 264 | toolbar (48, spans content and inspector)  |
|      one glass panel  | content: panes + terminal    | inspector 264 |
| ------------------------- status bar (28) ---------------------------- |
```

- **Rail:** `Workspace::render_rail`, `sidebar.rs`. Its first row is `rail_top` (traffic lights, drags the window, 8 px in full screen). Order: Sessions (badge), Files, Search, Agents (with the inspector on the right it shows or collapses the inspector and is never drawn selected), a divider, the pinned extensions, More; Extensions and Settings at the foot. History is the Sessions panel's Open | History switch (`seg-history`), the palette, not a rail item.
- **Sidebar:** the active tab's body, with `panel_title` on the top row. Sessions are in `render_sessions`.
- **Toolbar:** `Workspace::render_top_bar`, `topbar.rs`. Pane title left, actions right; nothing between them (the activity viewer is gone). It spans the content and the inspector, beside the full-height shell panel. Right: [extension capsule] and one capsule (terminal, search, Review button, inspector toggle).
- **Review button:** `topbar-review` in the capsule between search and the inspector toggle: a 34 px `tb_button` with the Lucide `GitCompare` glyph, `tinta_2`, `ceu` while Review is open (also `aria_selected`), tooltip "Show/Hide Review (⌘⌥R)". It dispatches `ToggleReview` and can be hidden from the toolbar menu (`wai.review-toggle`, "Review"); ⌘⌥R keeps working hidden.
- **Content:** panes are flat paper in an `h_resizable`, a `borda` rule between them in a split (no card, no focus ring), with the terminal below (`TERMINAL_HEIGHT` 288) as a flat strip on `terminal_view::ground` (the recessed fill, C's `paper-4`) under a top rule; its default text is `tinta_2`, so it follows the theme. `ground` is also the fill of diffs, tool output and your message bubble. All assembled in `Workspace::render`, `crates/wai/src/workspace.rs`.
- **Inspector:** `render_agents` (`agents_view.rs`), on by default (`agents_right`), in `agents-panel`. It follows the focused session: the Agents section (`agents_section`: that session's agent and its live subagents, each a glyph, name, status words and time, ids `inspector-agent`), "Why It Needs You" while it waits, and Proposed changes (`changes_section`) where there are edits. No Context section and no list of other sessions (the sidebar's Agents tab lists those). A Snoozed session shows only the Snoozed section. `section(title, body, cx)` is its hairline-topped block. The Agents heading is a 13 px section heading with the move and collapse buttons at its right; its rows are borderless. Agents are named by `wai_settings::agent_label`, in the inspector and the sidebar rows.
- **Status bar:** `render_bottom_bar`, `bars.rs`; flat paper in the stage column under the content (full width only in Settings and with the main area closed). `bottom_item` is the `.sb-item`: 24 px capsule, 13 px icon, 12 px muted text; an update (`Update to X`, download icon) is `ceu` and semibold, a failure reddens only its icon. Built-in items: MCP (plug), stopped extensions (circle-pause), usage (gauge), version; plus extension items declared with `bar = "bottom"`.

`crates/wai/src/layout.rs` is not window layout: it is the rules for dropping a session onto a pane.

## Extensions

Extensions do not style themselves. They send nodes and the host draws them with these roles (`crates/wai/src/ext_panel.rs`, node reference in [`docs/extensions.md`](extensions.md)). Do not add colour or size fields to the node schema.

| Tone | Colour | Where it shows |
|---|---|---|
| `neutral` | `nevoa` | default |
| `info` | `ceu` (blue) | `campo::tone_color`, `campo::tint` |
| `success` | `ok` (green) | same |
| `warning` | `ambar` (yellow) | same |
| `danger` | `erro` (red) | same; an `alert` with `neutral` also draws as danger |

An extension's `needs you` signal is not a tone. Orange is reserved for sessions, so an extension asks for attention with `warning`. Button `style`: `primary` is the one blue button, `danger` uses `campo::danger`. Bar items go through `bars::ext_item`.

**Nodes (part 6a).** A `card` and a framed `column` are `campo::card` (`noite_2`, `borda`, radius 10; selected = `boreal` border and 10% fill). A non-plain `list` is one group: `noite_2` rows with a hairline between, the ends rounded; plain rows float, selected = `boreal` 14%, hover `vidro_forte`. `table`: sentence-case 12 px heads over a `borda_forte` hairline, every other row a `tinta` 4.5% stripe, the last column right-aligned. `badge` is a capsule with a glyph for each tone (`campo::tag`). `alert` is a flat tinted row with a tone icon. `progress` is `boreal` on `vidro_forte`, `ambar` or `erro` by `tone`. Tabs and segmented selects are the `vidro` capsule track with a `noite` chosen pill. `log` is recessed with no border. `bubble` is `noite_2` tinted by tone with an outlined tail. Capsule fields: `campo::field` is `rounded_full`. `pixels` palette names map in `campo::swatch`: `ink`=`tinta`, `dim`=`nevoa`, `accent`=`boreal`, `signal`=`brasa`, `ok`, `warn`=`ambar`, `danger`=`erro`, `info`=`ceu`, `plate-1..6` and `plate-ink` (palette keys `plate.1..6`, `plate.ink`).

**Extensions manager.** `extensions_view/page.rs`: list (Installed or Available `campo::segmented_fill`, tile 32, state word with glyph, grey Update, Manage menu) and detail (tile 64, Update primary, Disable grey, Uninstall `campo::danger`, crash card with Restart and Copy Log, two-column facts, the "Show <name>'s panel in the sidebar bar" checkbox that drives the rail's hidden set, segmented Details/Features/Permissions, permission rows with tile icons). Tiles use `Tile` colours, never orange.

## Checklist for a new component

- Colours from `Palette` or `cx.theme()` only. No `rgb(...)`, `hsla(...)` or hex literals, except a white or black alpha for a scrim.
- Check dark and light. Run with each theme, or add a test that builds both.
- Keyboard: `tab_index(0)`, `focus_visible` with `theme.ring` (copy `render_rail` or `bottom_item`), Enter and Space click.
- Accessibility: `aria_label` and `role` on icon-only and custom controls.
- Test ids: `.test_support()` on clickable elements and `.debug_selector(|| "name".into())` on panels you assert bounds on, as in `topbar.rs` and `workspace.rs`.
- Sizes from the canonical table. Text via `fonts::ui(cx, base)`, never a bare `px` text size.
- Sentence case labels. No uppercase, no new font weight.
- Orange only for a session that needs the user. Red only for failure.
- Reuse `aurora::` and `campo::` helpers. If you add a reusable one, add it there and list it here.
- Run `cargo fmt --all`, `cargo check -p wai`, `cargo test -p wai -- --test-threads=4`.

## Not implemented yet

Surfaces that still have the old look, in plan order:

- Sidebar: no row-selection fade; no per-row `unread` weight (only needs-you rows are semibold).
- `shadow-panel` is on the rail, sidebar, agents panel and settings nav (`aurora::panel_shadow`, in the card's padded wrapper). gpui paints a shadow under a translucent fill, so it is painted in four content-masked strips around the card, never under it.
- Chat surface: the sheet floats over the transcript bottom instead of being attached to the turn. Remaining `is_dark()` in `edits.rs` and `view.rs` none; `aurora::tab`, `card`, `pill`, `badge`, `soon` still branch.
- Draft and start-screen states keep their part 5 look; the draft's error and clone states are not the mockup's `empty` card.
- Light mode keeps the old chrome of the plain `card`; not tuned.
- The themes are still named "wai Aurora" on purpose.
- Middle dots remain in a few accessibility labels (`agents_view::summary`, the agents toggle).
- Extension repos are not restyled. `wai-rotinas` has a new bottom item; it needs a `chore:` release.
- Editor: no git status letters in the Files tree; no file filter field in Search; the palette selection is the grey `list_active`, not a blue fill; no add/del line backgrounds inside the editor (none exist there).
- No palette key yet for the diff pair (add/del), the yellow text colour or a segmented-control track.

## Text size and rem (round C)

gpui-component sizes its widgets' text in rems and the window rem is the theme's `font_size`. wai sets the rem to `interface size * REM_SCALE` (13/14, `appearance::REM_SCALE`), 14.857 px at the default 16, so `text_sm` (buttons, inputs, menus) is the mockup's 13 px body. `fonts::ui(cx, base)` still returns `base` at the default size and scales with the interface size setting. Fixed sizes that must not move with the rem (insets that set a width) use `px()`.

## Stage views, panes and toasts

- Extensions is a stage view (`Workspace::extensions_open`): the rail's Extensions item is selected, the toolbar title is "Extensions", the inspector hides. Settings is its own full-window view; its nav links to Extensions.
- Nothing floats over content. A lone session pane has no header (the toolbar title); a split's panes have a 40 px in-flow header with the title (drag handle), usage, cost and close.
- Toasts: bottom right above the status bar, 340 px; over a prompt box they narrow beside the inspector or go to the top right. A toast's button goes under its text (`campo::toast::Below`).
- Glass panels have a softened border and a lit top rim (`aurora::glass_edge`, palette key `rim`). The palette is an opaque `noite_2` sheet: gpui has no backdrop blur. Alert buttons are flat grey (`campo::flat`); fields have 8 px corners.

## Round D additions

- **Toolbar title** (`topbar.rs`): the session's, a draft's, or the editor's active file; `Search` over an editor or an empty pane while the Search tab is open. Nothing sits between it and the actions.
- **Source Control section** (`agents_view::source_control_section`, id `inspector-source-control`): the inspector's block under Agents and Why It Needs You, an ordinary `section`. Branch line (`sc-branch`): 13 px `GitBranch` and the name in 12 px `tinta`, with the ahead and behind counts (`ArrowUp`, `ArrowDown`, 11 px `nevoa`, tooltip "Commits ahead and behind origin") at the right. Then the message box (`sc-message`: `noite_2` fill, `borda` edge, radius 10, 8 px over and under, a `xsmall` textarea in 12 px, 56 to 168 px high then it scrolls, a 24 px ghost `Sparkles` button at its top right that drafts the message), a 14 px hint line (`sc-hint`: `nevoa`, `erro` on a failure), the split primary button, and the groups Conflicts, Staged Changes and Changes. A group heading is 24 px: 12 px semibold `tinta_2` name, `nevoa` count, bulk buttons at the right. A file row is 26 px min, radius 8, `vidro` on hover: a 14 px `FileText` in `nevoa` for every file, the name in 12 px `tinta` that keeps its width, the folder in 11 px `nevoa` that gives way with an ellipsis, a git letter at the right (`ok` for `A` and `U`, `tinta_2` otherwise) and its stage, unstage and discard buttons shown on hover or focus. An empty group says why in 12 px `nevoa`; past 300 files it reads "N more".
- **Split primary button** (`source_control::view::primary_view`, ids `sc-primary` and `sc-split`): a `DropdownButton` full width, 8 px under the message. The primary part is the `primary` Button in `boreal` with `on_boreal` text, a 13 px icon for the action (`primary_icon`: Check, Plus, ArrowDown, ArrowUp, GitPullRequest) and its label (Commit, Create PR, Push and so on); while it runs it shows a `xsmall` spinner in place of the icon and reads the running words ("Creating PR…"). When the action cannot run both halves turn `secondary` (grey), and the chevron stays live. The chevron part opens a `PopupMenu` exactly as wide as the split (measured last frame, `SourceControl::split_width`) of the other actions in groups under separators; each item is its label in `tinta` and, when it has one, a 11 px note at 70 % `nevoa`, right-aligned and cut with an ellipsis when it does not fit; an action that cannot run is `disabled` with its label in the note ink, not hidden.
- **Pull request tag** (`sidebar::pr_tag`, ids `open-pr-red`, `open-pr-green`, `open-pr-grey`): in the row's meta column, in place of the agent name. A 10 px `GitPullRequest` (`GitMerge` once merged) and "#N", 4 px radius, 4 px side padding, 2 px gap, fill the tone at 12 % opacity and text the tone: `erro` for failed checks, a conflict or changes requested; `ok` once merged; `nevoa` otherwise (open, closed). The aria label is the tag, plus ", merged". Its subtitle (`pr::row`) replaces the idle words: "Checks running on #42", "Checks failed on #42", "Waiting on review", "Merged in #42"; a working or needs-you row keeps its own.
- **Pull Request section** (`agents_view::pull_request_section`, id `inspector-pull-request`): under Source Control, only once the session has a PR. A heading (14 px `GitPullRequest` in `nevoa`; "#N title" in 13 px `tinta`, truncated; "head into base" in 11 px `nevoa_2`), then one row per failed check (18 px `erro` disc with an X, the name, its duration at the right in 12 px `nevoa`), the checks summary (a `nevoa` spinner while running, an `ok` disc with a check when passed, and the running time as a clock, "0:40", in 12 px `nevoa`; under failed checks it reads "N other checks" with "passed" as the figure at the right), and review and conflict notes in 12 px `brasa_text`. Merged or closed PRs end it with a small `Open in Browser` button.
- **Watching section** (`agents_view::watching_section`, id `inspector-watching`): under Pull Request while it is open. While watching, three 12 px key and value lines (Checks "Every 2 min", Wakes, Stops; keys `nevoa`, values `tinta`), then two small buttons: `Stop Watching` (or `Start Watching`) and `Open in Browser`. A watch that stopped by itself shows why in 12 px `brasa_text` above the buttons.
- **Event row** (`ChatSession::render_wake`, ids `wake`, `wake-meta-*`, `wake-items`): the wake message of a PR watch in the transcript, drawn as a `step_line`, not as the user's bubble. A 14 px `CircleX` in `erro`, the title ("Checks failed on #42, wai woke Claude") and, at the right, what it counts in `erro` ("2 failed") and a 12 px chevron in `nevoa_2` (right when collapsed, down when open), as on a tool group. A click opens an `output_box` below it that lists the failed checks with their durations, "N other checks passed" and the comments; a second click collapses it.
- **Files tree**: git status letters (`M A D R U`) at the right of a row, 11 px semibold, `ok` for new files (`A`, `U`), muted otherwise. They come from `git::status_letters`, never from the UI thread.
- **Search**: two capsules, the query (search glyph, 22 px `case-sensitive` and `regex` toggles) and `Files to include` (comma-separated globs); the summary says `N results in M files`.
- **Form sheets**: a field with an error takes the `erro` edge and a 12 px `erro` line under it (`Enter a repository URL`).
- **Empty states**: first run (`Welcome to wai`, `Open Folder…`) and a missing agent CLI (`<agent> is not installed`, `How to Install`) use `campo::empty`.
- **Banners** wrap, never clip; their lead-in is semibold.
- Capture triggers: `WAI_SHOT_DIALOG=clone|clone-error|elsewhere`, `WAI_SHOT_EMPTY=1`.
- **Menu submenu**: a `PopupMenu` row that opens a second menu at its right (`menu.submenu_with_icon(icon, label, window, cx, ..)`, a chevron at the row's end). The row menu's items lead with a Lucide icon (Snooze `Clock`, Mark as Done `CircleCheck`, Archive `Archive`, Open to the Side `PanelRight`, Rename… `Pencil`). The row menu's Snooze is one (`sidebar.rs`, `snooze_menu`: the presets, a separator, Custom…; `timed_item` puts the preset's time, `18:00` or `9:00`, right-aligned in `nevoa`); a preset that cannot be picked now is `disabled`, not hidden. The same `snooze_menu` fills the banner's Change… button.
- **Undo toast**: a `Notification` with a `CircleCheck` in `ok`, a semibold heading ("Marked as done: {title}"), one 14 px line under it ("A new message makes it active again.") and a small `Undo` button below the text, left-aligned, not full width; the heading truncates to one line (`Workspace::mark_done`). Undo restores the lifecycle the session had, and only while nobody changed it since (`lifecycle_rev`); the toast dismisses itself.
- **Date and time dialog**: `campo::alert` with a `Clock` tile, the title "Snooze until" and one `DatePicker` field (minute precision, tomorrow 9:00 to start) in the body; the footer is `campo::alert_actions`: the primary `Snooze` (disabled while the moment is not ahead, `lifecycle::custom_ok`) then a flat `Cancel` (`Workspace::custom_snooze`).
- **Snooze banner**: a full-width `vidro` strip with radius 10 at the top of a snoozed session's chat (`ChatSession::render_snooze_banner`): a 14 px `Clock` in `nevoa`, the semibold lead-in "Snoozed until tomorrow at 9:00." followed inline by the regular `nevoa` text "Wakes early on an approval, a question or an error." (one line when it fits, wrapping when narrow), then the `Change…` button (it opens the Snooze menu) and `Wake Now`, both small default buttons. It wraps, never clips. The composer's placeholder reads "A new message wakes this session" while it shows.
- Capture triggers: `WAI_SHOT_LIFECYCLE=inbox|snoozed` (the inbox with a row's Snooze submenu and Why It Needs You; a snoozed session with its banner and the Undo toast).

## Worktree lifecycle additions

### Settings row with status line

`settings_view::worktrees::worktree_row` (ids `wt-row-<name>`, `wt-status-<name>`, `wt-actions-<name>`), the Worktrees page's rows inside a `card`, drawn with `setting(body, controls)` like every Settings row. The body is two lines, 2 px apart: the name in 13 px `fonts::ui` and the status line. The status line (`worktrees::status_line`, first line that applies) is a 12 px `Lucide` icon in a tone colour (`campo::tone_color`) and 12 px `muted_foreground` text: `TriangleAlert` in `ambar` "N uncommitted files", `GitMerge` in `ok` "Merged in #N, <age>", else `GitCommitHorizontal` in `nevoa` "N commits ahead of <default>". The main checkout's row is instead the branch in 13 px with a neutral `Main checkout` tag and the shortened path in the editor font, 12 px, `muted_foreground`. At the right: a `danger` `Delete` button only on a merged row, and a ghost `Ellipsis` icon button (tooltip "Actions for <name>") that opens the row menu. Script fields use the same row with a note under the field (`worktrees::script_note`): 12 px, `muted_foreground`, an optional 12 px icon (`Check` in `ok` for "Approved by you", `TriangleAlert` in `ambar` for "Not approved yet. wai asks before the first run").

### Script approval card

`chat::render::script_card` (ids `waiting-script-<n>`, `script-block`, `script-dont-run`, `script-always`, `script-run-once`), the transcript card of a session waiting to run a repository's setup script. `permission::frame` gives the 32 px `brasa` tile with an `on_boreal` `Terminal` glyph, the title "Run this project's setup script?" (13 px semibold `tinta`) and the body (13 px `tinta_2`). Under it the command block: radius 8, `vidro` fill, 12 px chat code face in `tinta`, a header line ".wai/settings.toml" over a `borda` rule, then the command wrapped. The action row, 8 px apart: `Don't Run`, the note "Asks again if the command changes" (12 px `nevoa`, truncates), `Always Run This Command` and the primary `Run Once`, all rounded full. Once answered, the card closes into `permission::closed` with the answer. The archive script asks the same question in a `campo::alert` dialog (ids `archive-title`, `archive-command`, `archive-dont-run`, `archive-always`, `archive-run-once`), the command in the same block under the body and the three buttons stacked, `Run Once` primary.

### Preparing worktree step group

`chat::render::prepare_group` (ids `prepare-<n>-title`, `prepare-<n>-count`, `prepare-<n>-step-<k>`, `prepare-<n>-meta-<k>`, `prepare-<n>-out-<k>`), in the transcript of a session that starts in a new worktree. A head line, 8 px apart, 13 px `tinta_2`: a 12 px `ChevronDown` in `nevoa_2`, a 14 px `GitBranch`, "Preparing worktree <name>" and at the right "N of M done" in 12 px `nevoa`. Under it a box (radius 10, `vidro`) with one line per step, 12 px wide and 8 px high padding, a `borda` rule between lines: a 14 px status mark (`Loader` in `nevoa` running, `Check` in `ok` done, `CircleX` in `erro` failed, `Hand` in `brasa` waiting for an answer, `Minus` in `nevoa` skipped), the title in 13 px `tinta` (code spans in the chat code face) and the duration or count at the right in 12 px `nevoa`. A failed step's output sits under its line in the recessed `output_box` (radius 10, code face 12 px, `tinta_2`).

### Inspector Worktree section

`agents_view::worktree_section` (id `inspector-worktree`, rows `inspector-worktree-<label>`), the inspector block between Agents and Source Control, only for a session in a linked worktree. An ordinary `section("Worktree", ..)` (13 px semibold `tinta` title over a `borda` rule, 16 px padding, 8 px between rows) whose rows are `fact` lines: 12 px, the label in `nevoa` at the left, the value in `tinta` at the right, truncated. Rows: Branch, From, Path (relative to the main checkout, ".worktrees/<name>"), Copied ("N files") and Setup (Waiting for you, Running, Done, Failed, Skipped); From, Copied and Setup come from the saved record and are left out without one.

## Agent tools additions

### Nested session row

`sidebar::Sidebar::open_row` with `nest_lines` (ids `("row-rail", ix * 8 + level)`, `("row-tick", ix)`, `("row-stem", ix)`), a session opened by another session, drawn under its opener in the opener's section. The row is the ordinary 44 px session row indented 22 px per level (`NEST_STEP`, so the left padding is 8 + 22 per level); rows stay contiguous. The lines are 1 px wide in `nevoa` at 45 % (`aurora::nevoa(cx).alpha(0.45)`), measured from the row's outer edge. The rail of each level sits at `(level - 1) * 22 + 16` from the left and runs the full row height, except where that ancestor was the last child (no line, a gap). The tick is the elbow into the row: 22 px from the row's top and 12 px wide. The stem goes from the opener's glyph down to the row, starting 32 px from the top of the opener's row; the last child's rail is only 22 px tall, so it ends at the tick. Hovering the row shows the tooltip "Started by <opener's title>" (and the same text as its accessible description). A child that needs the owner also appears again as a top-level row in Needs You; section counts count every row drawn, nested ones included.

Used by: the sidebar's Needs You, Working, Active, Snoozed and Done sections, and by nothing outside it (groups nest the same way, the work area's list does not nest).
- Capture trigger: `WAI_SHOT_AGENT_TOOLS=children` (the sidebar with a session that opened three children, one of them with a child of its own).

### Subagent row

`sidebar::Sidebar::subagent_row` (ids `("sub-row", key)`, `("sub-glyph", key)`), a Running or NeedsYou subagent of a session, drawn under that session's row (and under its nested sessions) in the session's section. One 24 pt line, one `NEST_STEP` (22 px) in from its session and joined to it by the nested row's lines (`SUBAGENT_LINES`: rail, tick at mid-height); 8 px side padding, 8 px between parts, 12 px text, no agent tag, no second line. Glyph (18 px, `glyph_box`): the working spinner for a Running subagent, the hand on a `brasa` disc for a NeedsYou one (its title and detail turn `brasa_text`), a `borda_forte` ring at 60 % opacity for an idle one; its tooltip and label are the state name. Then the title in `tinta`, " - " and the detail in `nevoa` ("<Tool>: <input>", else the last words, else the kind), truncated, and the age at the right, 11 px `nevoa`. The detail and age are `SubagentLine`, a view of its own that repaints on a chunk and every 30 s without rebuilding the sidebar; hovering the line shows it whole. Click, Enter or Space opens the session and the drawer on that subagent; the menu has Open and a Session submenu with the session's own menu. A subagent never makes its title semibold.

The idle fold row: when two or more subagents have had no event for 60 s (`IDLE_AFTER`) they fold into one row after the active ones (`("sub-fold", key)`): the same 24 pt line with the idle glyph, "<N> idle" in `nevoa` and a 12 px chevron at the right; clicking toggles it ("Show/Hide <N> idle subagents") and a lone idle subagent stays its own row.

The child chip: the right side of a session row that has subagent rows (`("open-chip", ix)`): a 6 px dot for the most urgent hidden child (`brasa` for NeedsYou, `ceu` for Running, none when all are idle), "+<N>" while the rows are hidden, and the chevron (right hidden, down shown), 11 px `nevoa`, before the time. The rows start hidden and the choice lasts until wai quits.

Used by: the sidebar's Open tab only.
- Capture trigger: `WAI_SHOT_SUBAGENTS=running|folded|needs` with the settings' `[theme] mode` (light or dark) in a throwaway `HOME`.
