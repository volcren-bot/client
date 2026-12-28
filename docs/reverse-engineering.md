# Reverse engineering the native client

Facts about the client's internals that the code does not state, and the steps for finding offsets again after a game update. Read this before writing or fixing an offset rule. Addresses are image VAs or RVAs from the build named next to them, and they move with every update. Use them only as hints when probing.

## Offset rules (`src/agent/src/client/offsets*`)

- A rule `find_<name>(pe: &Pe, ...)` finds a field offset or a function from structure that survives updates, such as a constant, the order of compares or the shape of a call. `find_offsets` (`client/hooks.rs`) parses the image once and hands every rule the same `Pe`. Tests use `Pe::parse(&image)`.
- Procedure:
  1. Find the logic in `standalone/` and pick something that native code must also have.
  2. Scan the code, map each hit to its function through `.pdata`, decode it with `iced-x86` and track which `[base+disp]` loaded each register. Confirm the hit by matching the surrounding flow.
  3. Require exactly one match. Anything else is a `ScanError`, so a changed shape fails the rule instead of hooking the wrong code.
  4. Store the result in an `ipc::state` layout type.
- Every build in `archive/` is regression data. Each rule must still find exactly one match on all of them.
- `archive/legacy/` holds older builds (from 2025-01). A rule should match every build from the last year when the data it reads hasn't moved there, since an anchor that holds across a year of rewrites is likely to hold through the next update. A failure is accepted only when the data moved (the client clock was a client field before 2026-10, the login provider's holder a global before 2026-07) or the feature is newer (the menu ranker and the UI-scaling getters arrived in 2026-09, the world switcher in 2026-11). `no_rule_panics_in_any_build` runs every rule but `find_highlights` on both folders, prints the `SURVEY` table with `--nocapture`, and fails only when one panics. A rule must return a `ScanError`, never panic: `find_offsets` calls each through `guarded`, which turns a panic into `ScanError::Panicked` so the rest still run (`find_packet_names` instead yields no names).
- The client global comes from `find_client`: the one 8-byte global dereferenced at the game state field, on every build since 2025-01. Rules that read client fields take it from there, not from the local player, whose world-view getter only exists from 2026-04.
- `lua_binding` reads two registration forms. From 2025-06 a binding's name is loaded with `lea rdx` and its code found after it. Before that, each `{code, name}` pair is built before one registering call: `lea rax,[code]` is stored first, then `lea rax,[name]`, so the code is the one loaded between the previous call and the name, and the code loaded after a name belongs to the next binding. Members of usertypes such as `osrs.MapCoord` only exist from 2025-06.
- `find_npc_model` finds the NPC definition field from its own check (load the definition, compare its size field to 1, set the bounds flag), not from actor names, so models keep working when the Lua bindings change. It holds from 2025-08; `finds_every_offset_in_archived_builds` checks it equals actor names' field.
- Leaf functions have no `.pdata` entry. `Pe::parse` adds every 16-aligned direct call target after `int3`/`ret` padding that ends in `ret` or `jmp` before the next padding to `Pe::functions`, with no unwind info, so a rule that walks the functions also sees leaves (the login panel x setter is one in older builds).
- Some functions are split across chained `.pdata` chunks. `chunk_root` walks back to the entry.
- Hash tables are custom chained tables, not `std::unordered_map`.

## Reference material and tools

- **rev216 debug build** (`archive.lostcity.rs/rsps/osrs-dump/`): a macOS x86-64 debug build of revision 216 (2024) with every function named, plus `symbols.txt`, `strings.txt` and `constants.txt`. Offsets and code shapes don't carry over, but names do (`jag::oldscape::TitleScreen::WorldSwitchRender`, `WorldSwitcherStructure`, the minimenu classes): find the code that uses a string there with `llvm-objdump -d --demangle`, then look for the same anchors in the current exe.
- **`standalone/`** is the decompiled Java client with the names from its API applied. Its version is in `standalone/VERSION`, and only about 93 of 730 classes are named. It is read only, private and git-ignored. `MAPPING.md` and `mapping.tsv` hold the renames and the field multipliers.
  - Obfuscated Java int fields store `real * k`. The native client stores plain values.
  - Ignore the junk extra parameter, the `try/catch` wrappers and the injected `getX`/`setX`/`rl$` methods. The code does not compile.
- **`archive/`** holds one exe per update, named `osclient-<version>.exe` after the game version, the same version as in the download URL (git-ignored); `archive/legacy/` uses the same names. Older Windows builds can be downloaded from `archive.lostcity.rs/oldschool.runescape.com/native/osrs-win/<version>/osclient.exe`. After each update:
  1. Copy the installed exe (under Bolt: `~/.local/share/bolt-launcher/`) into `archive/` as `osclient-<version>.exe`.
  2. Hash the exe itself, because the `.sha256` file beside it doesn't match.
  3. Add a row to `archive/README.md`.
- **`tools/memscan`** is a Linux-only crate outside the workspace (`cargo build --release` inside it). It reads `/proc/<pid>/mem` of a client running under Wine. Its scan modes are in `src/main.rs`.
  - Workflow: scan for a value you can see in game, change it in game, rescan to narrow the hits, then turn the hit into a rule.
  - Helpers: `dump.py` dumps `i32` fields for diffing, and `watch.py` prints `i32` changes with timestamps. `snapmenu.py` and `probe_region.py` hardcode addresses from one build.
  - Under Wine, a diff that skips stack regions (`0x7ffffe...`) misses objects on the main thread's stack, such as the menu.
- **gdb probing**:
  - Run `gdb -batch -x script -p <linux pid>` under `timeout -s TERM`. On SIGTERM gdb detaches from an attached process. `-batch` can ignore SIGINT while the inferior runs, so end a probe from inside its breakpoint commands: count hits and run `delete`, `detach`, `quit` at the limit.
  - Use `hbreak`, which leaves the code unpatched. Set `handle SIGUSR1 nostop noprint pass` because Wine uses that signal, and put `commands; silent; printf ...; continue; end` on each breakpoint.
  - Finish with `delete; detach; quit`. Never kill gdb while breakpoints are set.
  - Never use `hbreak ... if` on a hot function: gdb stops on every hit to check the condition, and the client froze. Test the condition inside `commands` instead.
- **Injector dumps**: `injector player-words <pid> <index> <count>`, `injector widget-dump <pid> <count>`, `injector cache-file <pid> <index> <group> <file> <out>`.

## Login provider (`offsets/login_provider.rs`)

- The welcome screen (login screen 0) asks a sign-in provider which button to draw. With no provider, or one whose checks are all false, it draws New User and Existing User. Otherwise it draws one wide button: Game Center (vtable `+0x70`), Google (`+0x78`) or Steam (`+0x80`), at `y + 58`, 20 px higher than the usual buttons. Game Center and Google also get a "Sign in with Email / Username" link; Steam doesn't.
- Chain: client vtable slot 8 lazily makes a `shared_ptr` at `client+0x68` and returns its address, so the holder object is `[client+0x70]`. Holder slot `+0x78` is the leaf getter `mov rax,[rcx+0x18]`, the provider. The holder's factory (slot 7) builds the Steam provider only when its Steam object (`holder+0x50`) has its initialized byte set: that byte is the result of `SteamAPI_Init`, which the client calls through a delay import after `SteamAPI_RestartAppIfNecessary`. Otherwise it builds a default provider whose checks are all false.
- The kind checks are per-class constants (shared `return true` and `return false` stubs), so the kind is the provider's class. The agent compares its vtable with the Steam provider's.
- Launching the client with Steam's environment variables (`SteamEnv`, `SteamClientLaunch`, `SteamAppId`, all 35 of them) doesn't change the screen; only a working Steam API does. The client never reads those variables itself.
- Anchors: the label is a global short string filled from the literal "Sign in with Steam" by a static initializer. Older builds (2026-10) copy it inline, reading its length byte first, so the rule anchors on the first reference into the string and takes the last provider method call before it as the Steam check.

## Menu (`offsets/menu.rs`)

- The menu object lives on the main thread's stack. The selected spell (Java's `widgetSelected` group) is a sub-object of it, found by `find_selection` through the native deselect and select functions.
- The minimenu (the `minimenu_vtable` class, where the click, rows and view offsets point) is a sub-object of the menu object: `+0x140` up to 242.3, `+0x170` from 243.1, when the menu object grew by 0x30 there and by another 0x10 further on. `decode::menu` finds it at run time by its vtable.
- **Open flag** (`find_menu_open`): the menu object holds a pointer to its active view, null while the menu is closed (`+0x7c0`, `+0x800` from 243.1). Its methods store `lea [this + view]` into it for the minimenu or another view object (`+0x540`/`+0x580`). The rule takes the minimenu's offset from where its constructor is called (`lea rcx,[this+A]`), then the one field stored from both `this+A` and another sub-object, lying after all of them.
- Rows are 22.5 px high with a 16 px header. The Java client's 19/15 is wrong for the native client.
- **Order**: the minimenu registers its sort rules in one function (it takes the rank function's address, `find_menu_order`; the 2026-11-05 build: `0x140373210`) into a list at `minimenu+0x1b0`. The rule registered last decides first. From most to least significant: the rank score (higher first), entries about your own player, `action` (`ids+8`) ascending, the 64-bit key at `ids-8` descending, `index` (`ids+4`) ascending, the left-click swap hook (`minimenu+0x290`), `priority` ascending. The client only stores the sorted rows while the menu is open (built by the open routine into `minimenu+0x140`), so a closed menu is sorted by `decode::menu` with the same chain. Lines that tie on every rule keep the order the client added them in (the entry list's order, Cancel first): checked live in 243.2 on two inventory items whose `Use` shares priority 5 with another option (`Use` before `Functions` on Explorer's ring 3, before `Tele to POH` on 9790), which a pile's `Take` lines never do since each has its own key at `ids-8`.
- **Rank** (`ranker`; its callees give `find_menu_settings`): cancel -4, Examine priority -3, an NPC whose type has the follower flag (`+0x15b`) while the follower setting (`minimenu+0x27a`) is on -2, a widget with `category` <= 1 +1, then `category` (`kind+1`): 0 -> 0, 1 -> -1, 2 -> -2, 3 -> -2 when the player attack option (`minimenu+0x278`) puts this player on right click, 4 -> -2 when the NPC attack option (`minimenu+0x279`) does, else 0.
- **Attack options**: 0 compares combat levels (the NPC type's `+0x11c` or the player's `+0x780` against yours: higher is right click), 1 is always right click, 2 left click, 3 hidden, 4 right click when the entry's flag byte (`kind+3`) is set. For players, when the entry's team byte (`kind+2`) and your team (player `+0x790`) are both set, a team mate is right click and anyone else left click. Players with an index above `0x7ff` are never deprioritised. NPC entries hold the NPC type id in `id`.
- The client doesn't store the menu's geometry. It lays the menu out every frame and keeps the result on the stack. The agent calls the layout routine itself (`find_menu_layout`) after the draw step, on the game thread, while the menu is open: `fn(view, out: *mut [i32; 26], path: &std::vector<u64>)`. An empty path means the menu, and row indices mean a submenu.
  - You can recognise the routine because it refuses paths of 5 or more submenus and calls itself for the parent.
  - The view is the minimenu's list view (`minimenu+0x158`, also vtable slot 3).
  - Inputs:
    - The anchor written on the right click: `view+0x10`, holding x, y, area w and h.
    - The style block at `menu+0xac`: caps, scrollbar width, paddings and the header flag.
  - Row width is the font width of `option + " " + target`. The space stays when the target is empty.
  - The open rows are `minimenu+0x140`, which leaves out hidden entries.
- **Stay open**: the menu stays open while the mouse, rounded to interface units, is inside any open level's rect grown by the input handler's margin (`+0x18`, set to 10 in the constructor). The margin is in the caller of the layout routine that grows the rect by a field and its double.
- **Submenus** (Java's `Menu.au[]`) are rows too.
  - A row is 24 bytes: the source entry list (0x150-byte entries), the index in that list, and a pointer to the submenu's rows vector, or null.
- **Entry tile**: a loc entry holds the loc's world origin tile at `ids+0x14` (x) and `ids+0x18` (y), so same-id locs on different tiles are told apart there. `index` (`ids+4`) is -1 for locs.
  - The open path is the minimenu's `std::vector<u64>` of parent rows, then its open row (-1 for none).
  - The stay-open check lays out every prefix of that path. The agent does the same.
- **Edit mode** (`find_menu_editor`, `offsets/menu_editor.rs`): the header's edit button swaps the open view for a second minimenu-shaped object in the menu object (`+0x580` in 243.1), the one other view `find_menu_open` sees. It shares the minimenu's base class, so rows, view, open path and submenu pointers sit at the same offsets and the same layout routine places it; the agent finds it at run time as an active view that isn't the minimenu.
  - Its entries are their own class (0x130 bytes): option, target, a kind (-1 subject, -2 Cancel, -3 Reset, 999 Walk here, else the option's own number) and the entry's path of rows. The rule reads them from the row text getter, which shows the target for kind -1 and the option otherwise.
  - The edit menu's draw routine is the function that calls both the layout routine and that getter and compares the kind with Walk here's number. Its callees give the control boxes function (`fn(view, out: *mut [rect; 3], layout, row, any_row_has_submenu)`: move-first, move-down, then hide or star on the right, squares of a font-sized side), the entry path check and the header title getter, which reads the Shift flag (`view+0x40`, then `+0x3d`).
  - The draw routine shows move-first on every option but the first, move-down on every option but the last, and the right button on options whose kind is not negative or Walk here's: a star when the list is nested or the entry's path differs from the list's (a promoted submenu option), else hide. Reset, the last row, has none; the subject list has none.
  - The header's edit button is a square at the header's right end, inset by the layout's `+0x60`.
- **Entry swap files** (`entryswaps.dat`, `entryswapsalt.dat` for menus opened with Shift held, in the account's `users\<id>` folder): version line `1`, then a line per subject the edit mode changed, written when the menu closes. `subject,option,...`: the subject is its name without tags or level (`#<id>` and `>` paths are written when the client keys it so). Options in order, then hidden ones: an option before those not listed, `-` below Walk here, `!` hidden, `a>b` submenu option `b` of `a` promoted with the star. `\` escapes `,`, `>` and `\`, and a leading `!`, `#` or `-`. Reset and an order equal to the client's own remove the line. Shift is read when the menu opens, not when edit mode is entered. Items are keyed by name (`Book of the Dead,Reminisce>History and Hearsay`, 243.2).
- **How a swap rule matches** (243.2, from the code: saver at `0x14031f580`, rule matcher `0x14031db60`): a rule is an id (`-1` for none) and a list of segments, written `#<id>` then `>` and the segments joined by `>`. The edit mode only creates rules with id `-1`, so `#` appears only when a file was edited by hand (the loader keeps and rewrites it). A line's path is the line, then its submenu openers up to the top-level line. An id rule compares the top-level line's entry dword at `+0x128` (the `id` the agent reads, the component for an interface item) and never compares segment 0, the name; a name rule compares segment 0 with the line's target after leading and trailing tags are cut, everything from `(level-` on is dropped and the rest is trimmed. Later segments name submenu openers, so `Book>Reminisce` orders the Reminisce submenu's own list. Names and options compare case-insensitively (byte `tolower`), skip `<tags>` in the line's text, and take `*` as a wildcard (`0x140333ff0`). A subject of only stars is refused. Each line's sort key comes from the first rule, in file order, whose subject matches and which lists the line's option (`count - index`, or `count - index - 1` for the options below Walk here). Hidden options are kept in a separate list, and a line is hidden when any rule for its subject hides its option. `,`, `>` and `\` are always escaped; a leading `!`, `#` or `-` is escaped only in options.
- **Swaps on a closed menu** (checked live in 243.2): the client's closed entry list stays unswapped and holds no submenu lines; a submenu's lines are built into their own list object (entries vector at `+0x18`, like the main list at `menu+0x240`) when the menu opens, and a promoted one is then an ordinary top-level row pointing into that list. The up-text does apply the swaps on hover, promoted options included ("History and Hearsay Book of the Dead / 7 more options"); its ` more options` is a static string only its initializer and destructor reference, and the built texts sit in a text cache, so the agent doesn't read it. The agent sorts with the client's rule sets (below) and the injector places a promoted option from the subject's cache definition. For an interface item, `id` is the component (`9764864`, 149:0) and `index` the slot; the item is the component child at that index. Also checked live (243.2): a name rule matches a `(level-41)` target (`Bandit`, Walk here first); `set_left_click("Walk here", …)` writes every option below Walk here; a Shift-set promoted option comes first with Shift held (up-text `History and Hearsay Book of the Dead / 7 more options`); a file whose version line isn't `1` leaves the client's set empty; two cows under the mouse at once give two subjects in the client's order, with and without a `Cow` swap (Lumbridge); a player's lines (Walk here with their name, Follow, Trade with, Report; Attack hidden by the setting) match with "Disable player options" off.
- **Submenu options in cache definitions** (243.2 cache, checked by decoding every item, NPC and loc). Items list them with opcode 43: the inventory option's index (0-based, opcodes 35 to 39), then numbered names up to a 0 (glories, rings of dueling, Book of the Dead). NPCs and locs give one child per opcode, and the same three forms appear in items, NPCs and locs:
  - Item 200, NPC 251, loc 100: option index (0-based, opcodes 30 to 34), child number (u8, from 1), name. A child of the option's submenu (Zahur's `Decant>Decant-potions`, `Decant-coconut-milk`; fairy rings' `Favourites>Favourite 1` to `10`). Checked live on Zahur (243.2): with `Zahur,Decant>Decant-potions` the closed menu, the opened menu and the up-text all put `Decant-potions` first.
  - Item 201, NPC 252, loc 101: option index, varbit (u16, `0xffff` none), varp (u16, `0xffff` none), min and max (i32), text. The option's text while the varbit, else the varp, is in `min..=max`; an empty text hides it (fairy rings' `Last-destination (AIP)`, Hans's `Age`). The client already applies these to the menu lines, so nothing reads them.
  - Item 202, NPC 253, loc 102: option index, child number (u16), then as above. A child's text under a condition, empty to hide it (by the data, fairy ring favourites are hidden until set, then named by their code; not seen live).
  - No condition overlaps another for the same line and every conditional child has its plain one, so the first matching condition is taken and a child with none matching keeps its plain name. No item uses 200 to 202 in 243.2: which option list they address is unchecked, so `decode_obj` skips them. NPC and object lines carry the option's index as `priority - 1` (Rug Merchant: Talk-to 1, Travel 3), which finds the submenu even when a hidden option or a conditional text changes the line's name. An NPC line's `id` is its type and an object line's (kind 3) its loc id; the definition shown is found through its transforms (`npc_type`, `shown_locs`).
  - Every child in these forms is a plain name, so a submenu is one level deep (Construct. cape(t)'s `Teleport`, Explorer's ring 3's `Functions` and the Book of the Dead's `Reminisce` all come from opcode 43). A promoted option's `parents` therefore holds one option; a longer path can only come from a hand-edited file, matches no line and is left alone.
  - Worn equipment takes its options from item params 451 to 458, a flat list with no submenus: the worn Explorer's ring 3 shows `Teleport`, `Energy`, `Alchemy`, `Check` as top-level lines, though its inventory menu puts `Energy` and `Alchemy` under `Functions`, and its editor list has no star (checked live, 243.2). The worn Max cape is an exception: its opened menu does have submenus (`POH Portals`, `Skilling Areas`), whose names differ from the carried one's single `Teleports`. Nothing is placed for worn items.
- **Swap rule sets and the sort** (243.2; the same records since 241.1, the first archived build with the menu editor; `offsets/menu_swaps.rs`, `decode/src/menu_swaps.rs`): the menu owner object (the decoder's `object`, whose `+0x170` is the vtable sub-object) holds three rule sets of `0x30` bytes: plain at `+0`, Shift at `+0x30`, and a third at `+0x60` that nothing loads, saves or edits (empty live; ignored). A set is a vector of `0x40`-byte rules (id `+0`, segment vector `+0x8`, option-path vector `+0x20` of `0x18`-byte segment vectors, count of options above Walk here as a byte at `+0x38`) and a vector of `0x38`-byte hidden rules at `+0x18` (the same, without the count). A segment is `0x68` bytes with its text first: byte `+0x17` with the top bit set means a pointer at `+0` and a length at `+8`, else the text is inline with length `0x17` minus that byte. Each frame the client points `+0x808` at the Shift set while Shift is held, else at the plain set (`lea rdx,[rcx+0x30]; cmove rdx,rcx; mov [rcx+0x808],rdx`), and passes it to the sub-object's build as `+0x290`; `+0x298` is the third set. The sub-object's sorter (`+0x1b0`) runs one stable sort per registered step in order, so the last step decides most: rank (descending; a nonzero key from `+0x290` makes the category 0 or 2 first), own player, `+0x130` ascending, the order key descending, the index ascending, the `+0x290` swap key descending, the `+0x298` key descending, the priority ascending. A subject's lines tie on `+0x130` and the index, so swaps order lines within a subject and move between groups only through the rank. A line takes a swap key only when its priority is neither `0x7ffffffe` (an NPC's or object's Examine) nor -1, it isn't Cancel, its kind isn't 1 (Walk here) or 6 (a player), and its byte at `+0x14e` is 0 (`0x1403264a0`); hidden rules apply to any line.
- **Menu filters** (243.2, `offsets/menu_filters.rs`): before sorting, the build drops every line for which one of the predicates in the sub-object's filter list (`+0x240`, filled by `0x140323ad0`) returns true. Most test a settings byte of the sub-object and fields of the line: `+0x27b` to `+0x27d` drop NPC, object and ground item lines (kinds 2, 3, 4), `+0x27e` lines whose byte `+0x14f` is 2, `+0x27f` lines of priority -1, `+0x281` interface lines, `+0x282` Walk here lines of category 1, `+0x283` lines whose `+0x14e` is set, `+0x284` players' lines, `+0x285` Cancel, `+0x286` the Examine of NPCs and objects (priority `0x7ffffffe`), `+0x287` to `+0x28a` kinds 4, 3, 2 and 9, `+0x280` lines whose word `+0x144` is not negative unless they are Walk here, and player attack set to hidden (`+0x278` 3) drops category 3. The bytes are game settings: under "Use these toggles to disable specific minimenu options" in All Settings, "Disable player options" is `+0x284` and "Disable examine" `+0x286` (both checked live by toggling), with "Disable entity options" beside them. The agent reads these predicates from the code (a compare of a byte, word or dword against an immediate, then a jump to `xor al,al; ret`, ending in `mov al,1; ret`, following one tail jump) and the decoder applies them with the live settings bytes. It also drops an NPC's `Attack` while NPC attack is hidden (`+0x279` 3, `0x140324b90`, a string compare). `0x140324ac0`, reached through a `jmp` thunk like the others, drops NPC lines (kind 2) whose type has byte `+0x15a` set, which NPC opcode 122 sets (a follower; opcode 123 sets `+0x15b`, the rank's low-priority follower flag), unless the NPC is one of the local player's: `client+0xcca8` is a vector of i32 slots, each looked up in the table the global `0x15b7560` points to (4-byte rows, NPC index in the low u16), so other players' followers have no lines, as the hider's `follower && !local_follower` (`find_follower_filter`; the decoder reads the flag from the NPC's own definition pointer; not seen live, no other player's follower was near). `0x140324c20` (thunk `0x140334960`) handles lines whose i16 at `+0x144` names a world entity (-1 none, 0 the main world): it drops a line by the entity's state and a per-entity mask, which keeps everything by default. The agent doesn't apply it: it was never seen dropping a line, and a wrong offset would hide lines the client shows. The hidden swap rules are handled by `decode::menu_swaps`.

## Login world switcher (`offsets/world_select.rs`, `decode/src/world_select.rs`)

- Rewritten in 243.1: rows in 2 columns (6 in compact view), sort headers, game-mode, region and members/free-to-play filters, pages with arrows. The old box grid and its rule don't apply to older builds, so the archive tests expect world select only from 243.1.
- The switcher is a 0x188-byte heap object behind a global pointer, null while closed. It holds a filtered list (object at `+0x8`, count at `+0x18`, data at `+0x20`), a state block (`+0x78`: selected world as an index into the master list, hovered, page, compact byte), the sprites (`+0xe0`) and a layout object (`+0x180`, 0xf8 bytes) of `{x, y, w, h}` rects and row metrics in the switcher's own 765x503 units. On screen x is `(login panel_x + x) * scale` and y is `y * scale`.
- Lists are 16-byte entries with the world pointer at `+8`; the master list is a global count followed by the data pointer. A world record keeps id `+0`, types `+4`, players `+8`, activity string `+0x28`, location `+0x40`.
- Hit test: `index = (page * columns + column) * rows + row`, columns filling top to bottom; a row is `(y - list.y - row_offset) / row_height`, a column `(x - list.x) / (list.w / columns)`. Clicking a row switches world and closes the list; Escape closes it without switching.
- Anchors: the function using `"sl_flags"` loads the sprites; its caller is called by the open function, which tests the global with `cmp [G], 0` and passes `[client + current world]` to the next method. Methods called with `rcx = [G]` include the input dispatcher (open byte, layout, state, list) and the render jump; the input handler gives the hit test (layout fields) and the state stores; the render's parts give the arrows (loaded just before the page-count call) and the header (master list, world record fields through the world-box function).

## Chat (`offsets/scripts.rs`, `offsets/chat.rs`)

- `Messages` is found through the CS2 interpreter. The range dispatcher sends opcodes 5000-5099 to one switch.
  - Case 4 (`chat_gethistory_byuid`) holds the uid lookup in a global hash table, followed by type, cycle, name, sender and the text at `+0x88`. That text has `[HH:MM] ` prepended when the timestamp setting is on.
  - Case 30 exists only in the native client. It pushes the text as received (`+0xa0`) and calls the stamp chooser: mode 1 is UTC (`+0x28`) and mode 2 is local time (`+0x10`).
- No epoch is stored. The injector converts a message's cycle to a time with the client cycle (`clientclock`, opcode 3300, read from a global), which ticks 50 times a second.
- Messages are `shared_ptr`s. Dialogue lines are logged as type 114 `"Speaker|line"`.

## Scene loader and instances (`ipc::read::map_regions`, `offsets/scene_loader.rs`)

- A `shared_ptr` member of the client object holds the scene loader L. The packet dispatcher calls one of two methods on L, one for normal scenes and one for instances. Each method stores its vtable into a fresh builder (`0xf8` or `0xb0` bytes), stores the builder at `L+0x28` and sets L's instance flag byte to 0 or 1 (it was `+0x54dd`; `find_instance_flag` finds it). These two methods and the dispatcher are the anchors if the rule breaks.
- L layout:
  - `+0x10` is the world view.
  - `+0x38` is the inline template table (`instanceTemplateChunks`): 4x13x13 entries of 16 bytes, each `(chunkX, chunkY)` plus the plane as an `i64`. The index is `(plane*13+col)*13+row`.
  - Entries the packet doesn't fill are not cleared, so the table can hold stale data. Use the builder's vector for the list of source squares.
- Builder layout:
  - `+0x58` holds a copy of baseX and baseY.
  - `+0x68` is a `std::vector` of 0x88-byte records: `i32 x, y` (map square), `x<<8|y` at `+0x10`, then the per-plane sub-records.
  - Outdoors the records are the squares around the player. In an instance they are only the source squares (Tempoross: one record, 47,44).
- Other objects carry stale copies of baseX and baseY that look live but never change. Match by structure, not by value. `map_regions` requires exactly one builder vector of the right shape.
- Instances sit at x >= 6400, so `in_instance` is a coordinate test.

## Projectiles (`offsets/projectiles.rs`)

- The client object holds a circular list. Its head is a sentinel node (next, prev, size at `+0x10`), and each node holds a `shared_ptr` with the projectile at `+0x18`.
- Anchor: the update function (Java `Projectile.am`) is the only code that reads the double `0.02454369`. Its first chunk is chained, so the rule uses `chunk_root`. The function gives every field except the id:
  - start cycle: the first compare
  - target position, then source position: two calls to one helper (`edx` actor, `r8d` x, `r9d` y, level on the stack), each followed by a `sub` of the end or start height
  - the `moving` byte, slope and start position
  - end cycle: `- cycle + 1`
  - x, z and y doubles, in the order they are written back
  - orientation: the first `and 0x7ff` store
- The only caller is the loop, which compares the end cycle with the client cycle global. A client method `mov rdx,rcx; add rcx,list; jmp loop` gives the list offset.
- The constructor ends by reading the id back to look up the spot animation.
- Positions are world tiles. Actor references are NPC index + 1 or -(player index + 1), and 0 means none. The server often sends no source actor, including for your own bolts. `z` is measured from the heightmap's zero, so the height above the ground is the bilinear height minus `z`.

## Spot animations on tiles (`offsets/spot_anims.rs`)

- Java's `GraphicsObject`. An actor's own spot animation is the actor's `graphic` field, not this list.
- The list lives in the world view (`+0x160`) and has the same node shape as the projectile list.
- Anchor: the constructor is a function of at most 0x200 bytes that calls `lookup; mov rdx,[rax+8]; mov edx,[rdx+8]; call init` and stores its parameters in `this`.
  - The id is the register passed to the lookup, and the level is the value stored from `r9d`.
  - The three stack parameters are x, y and z.
  - The start cycle is `add edx,[rsp+n]` (delay plus client cycle).
- The constructor is reached through a `make_shared` thunk from the spot-animation packet handler, either directly or through an allocating wrapper. Each site then appends to the list (`lea rcx,[view+list]` or `add rcx,list`), which gives the list offset.
- z is the ground height minus the height sent, so negative is up. The archive tests pin each build's fields.

- Live trigger: Telekinetic Grab on a ground item places id 144 on the item's tile. Teleports and similar spells set the actor's spot animation instead.
- The agent reads the main view, plus the player's view when the player is on a boat. The overlay draws only the main view.

## Actor path and server tile (`offsets/actor_path.rs`)

- `pathX`, `pathY` and `pathLength` hold scene tiles, newest first. Entry 0 is the tile the server last set. The fine position lags it by a tick or two. The world tile is the view base (`view+0x24`, `+0x28`) plus entry 0.
- Anchor: the path reset `(rcx actor, edx x, r8d y)` (Java `Player.ax`). It is a leaf with no `.pdata` entry, and it computes `local = (size + 2*tile) << 6`.
- `pathX` and `pathY` are `int[10]`; the archive tests pin each build's offsets.
- The receive hook compares the server tile at its start (see Packets).

## Animated objects (`offsets/loc_animation.rs`, `client/scene.rs`)

- An object whose model plays a sequence has an animated renderable in place of its model. Its constructor stores one vtable at `+0` and sets up two sequence players `0x20` apart, each with its frame state at `+0x14` set to `0xffff0000`.
- Anchor: the sequence setter `test edx, edx; js; cmp [rcx+seq], edx; je; mov [rcx+seq], edx`. The rule takes that setter's callers that look like the constructor, and the sequence field is the first player plus the setter's offset (`0x50` in 243.1).
- A scene object's renderables with that vtable give `Loc.animation`. Object animations arrive inside the zone batch packet, so a named top-level packet hook never sees them.
- Found from 232.1 on; 231.1 and older builds lay the renderable out differently.

## Movement poses (`decode::world::PLAYER_MOVEMENT`)

- Eight `i32`s at `+0x280`, right after the size: stand, turn left, turn right, walk, walk back, walk left, walk right and run.
- The poses come from the appearance packet, so they follow the weapon:
  - unarmed: 808, 823, 823, 819, 820, 821, 822, 824
  - staff: 813, 1209, 1209, 1205, 1206, 1207, 1208, 1210
- The pose at `+0x4b8` is one of these unless something overrides it, such as a tightrope or a ledge.
- To find them again: `injector player-words <pid> <index> 400` while wielding a known weapon, then look for the run of eight values.

## Packets (`offsets/packets.rs`, `client/packets.rs`, `offsets/packet_layouts.rs`, `offsets/packet_names.rs`)

- **Network thread, receive**:
  1. Reads one byte through a buffered recv wrapper that every socket reader shares.
  2. Subtracts the next ISAAC byte. If the result is `>= 0x80`, a second opcode byte follows.
  3. Looks up the size in an `i32` table of 151 entries. -1 means a length byte follows, and -2 means a length short follows.
  4. Reads the payload and pushes a kind-3 node (opcode at `+0x10`, buffer at `+0x18`) on a lock-free list at `connection+0x20`.
  - ISAAC masks only the opcode. The payload is plain.
- **Game thread, receive**:
  - The dispatcher, which has a 151-case jump table, calls `receive(connection, out) -> bool`. It writes the opcode at `out+0` and moves the buffer into `out+8`.
  - That function is the receive hook: one call per packet, plus at least one call per frame when the queue is empty.
  - The dispatcher calls `receive` only after the previous handler returned, so the start of the hook sees the effects of every packet.
  - Game updates reorder the opcodes and the reads inside a packet (the large varp packet went from `u16leadd,i32:2.3.0.1` at 40 to `i32:1.0.3.2,u16be` at 66), so nothing may key on an opcode number or a field position: use the names below.
- **Buffer object**: `+8` allocated size, `+0x10` data, `+0x18` cursor. No code shape names `BUFFER_SIZE`. The data and cursor offsets come from the opcode writer.
- **Send**:
  - The packet constructor (`js.ac`, 97 call sites) takes `(packet, type, cipher)`. It stores the plain type at `packet+0` and writes the opcode through the opcode writer (`byte = opcode + next cipher byte`).
  - The network thread pops the queue at `connection+0x30` and calls `send(connection, result, packet)`.
  - The hook reads the type, so it never needs the cipher. The first data byte is the masked opcode, and a variable-length packet has its length right after.
- **`find_packets` chain**:
  1. The opcode writer: at most 0x80 bytes, a byte `add`, `mov r32,0x100`, an indexed byte store and one call.
  2. Its only caller, the constructor.
  3. The send function: at most 0x60 bytes, one call, loads at the data and cursor offsets from `r8`.
  - The receive function is found independently.
- **Layouts** (`find_packet_layouts`) are published to the loader live, so this needs no step after an update.
  - Each case's reads go through small buffer read functions. A tiny interpreter classifies each one on probe bytes: byte order, the `x`/`x-128`/`-x`/`128-x` transforms and signedness from the caller's `movsx`.
  - Big-endian reads first test a global against `0x03020100`. The interpreter takes that test as equal.
  - A case's layout is its reads up to the first branch. It is kept only when the widths sum to the size in the table.
  - The size table is found as the one `lea r,[rip+table]` right after a `jae` whose values (as many as the jump table's bound) are all in -2..512, with more than 10 distinct values.
  - Strings, smarts and loops have branches, so they don't classify. 86 of 151 packets get a layout, and none differs from what the Java client reads.
- **Names** (`find_packet_names`) come from what a case's handler does, matched against offsets other rules find. Each name must match exactly one case or it is left out and the agent logs it.
  - `TICK`: the empty case that starts with `inc dword [client + tick count]`.
  - `VARP_SMALL`/`VARP_LARGE`: the 3- or 6-byte case with a `u16` and a 1- or 4-byte field that calls a function loading the varps data pointer (`find_varps`). The `u16` is the id.
  - `SYNTH_SOUND`: the 5-byte case that calls the sound queue the `playSound` Lua binding jumps to. The queue takes `(edx id, r8 loops, r9 delay)` (the binding defaults loops to 1 and delay to 0), so a register trace from each read to those arguments gives the roles.
  - `MESSAGE_GAME`: the variable-length case whose first read is the smart reader (`cmp r8b,0x80`, `+0x8000`), then a byte compared with 1, that calls a function reaching the chat history table (`find_chat`) within 3 calls with the smart value in `edx`. The payload is `smart type, u8 has name, [str name], str text`; strings are CP1252 and zero-terminated.
  - `names_packets_in_archived_builds` pins the opcodes and role order of 243.1 (`TICK` checked live on 2026-11-23); every other archived build must name all five packets.
- **The fallback table**: `tools/packetdefs/gen.py` produces `src/loader/src/packet_defs.tsv` from `standalone/` (`ServerPacket` `jc` sizes plus the reads of the `Client.iy` handlers).
  - `--exe` checks the native size table against `jc`.
  - `names.tsv` names packets and their fields in wire order. Check the order against the Java handler.
  - After an update, rebuild `standalone/` first. This step is optional because layouts don't depend on it.
  - Sent packets aren't covered.
  - Tests: `cd tools/packetdefs && python3 -m unittest test_gen`.
- A packet with no payload has a null data pointer.

## CS2 interpreter (`offsets/script_runs.rs`, `client/script_runs.rs`)

- The event runner is the one function of 0x200 to 0x800 bytes that compares with every placeholder `0x80000001..0x8000000a` and has a `sub 10` followed by `cmp 7`.
- The agent hooks only the event runner, which handles nearly all runs. The interpreter, the trigger runner and the script-by-trigger runner are not hooked.
- The interpreter's signature is `(ctx, &{control, Script*}, max_ops, ?)`. Script fields: `+0x30` instructions, `+0x48` int operands, `+0x78` long operands, `+0x80`/`+0x84`/`+0x88` local int/object/long counts.
- Event fields:
  - `+0x8c` type: 76 for ordinary scripts. 10..17, 0x12, 0x55 and 0x56 are trigger types.
  - `+8` argument count.
  - `+0x10` argument vector of 0x28-byte variants (kind byte at `+0x20`: 1 int, 2 string). Argument 0 is the script id.
  - `+0x48`/`+0x4c` mouse x/y. The placeholder ints `0x80000001..a` are filled from the event.
- The Script's id is at `+0x18` for event runs. Scripts found by trigger show `0xfe310000` there, so their id is unknown.
- An idle account runs about 2000 scripts a second, mostly two per frame.

## Varcs (`offsets/varc_setters.rs`, `client/varc_log.rs`)

- Only the interpreter's varc opcodes write varcs: 42/43 int, 51/52 long, 49/50 object. Server varc packets run scripts.
- The opcodes call methods on one `Varcs` object, which holds a map from index to a variant.
- The setters share the getter's map search and end with `mov byte [varcs+0x80],1`, a dirty flag that makes the client save the varcs.
  - `mov r11b,1` marks the int setter.
  - `mov r11b,5` marks the long setter.
  - The setter with neither is the object setter, which takes a `variant*`.
- A variant is 0x28 bytes with its kind at `+0x20` (2 is a string).
- A string is 0x18 bytes: up to 0x17 inline characters, with the room left in byte `+0x17`. When that byte's top bit is set, the string is on the heap with its pointer at `+0` and its length at `+8`. The empty string is all zeros with `0x17` in the last byte.

## Item containers (`offsets/values.rs`, `offsets/item_setter.rs`)

- The containers are in a global hash table (inventory 93, equipment 94, bank 95). A node is `{id +0, items vector +8, quantities vector +0x20, next +0x38}`.
- The slot writer `set_slot(ecx container, edx slot, r8d item, r9d qty)` (Java `setItemTableSlot`) is the one function that:
  - reads both table globals (buckets and count),
  - calls one resize function twice,
  - and makes two indexed 32-bit stores.
- The writer is split in two chunks, so the rule reads from the first chunk on to the padding. The getters read the same globals but neither resize nor store.
- A full bank update is a few hundred calls in one tick.
- Removing a container is a separate function that isn't hooked, so the log only shows a container being recreated (`old_known` false).

## Ground items (`offsets/ground_items.rs`)

- The server's obj add packet carries more than the Java client reads: ticks until public, ticks until despawn, ownership (0 none, 1 you, 2 another player, 3 group ironman), a never-public flag and option flags. It comes standalone with a packed absolute coord (`z | x << 14 | level << 28`, 17 bytes in the 2026-11-05 build) or inside a zone batch with a zone-local coord.
- Both forms call one insert function (`0x140075e70` in the 2026-11-05 build) with the fields as stack arguments in that order. It stores the two timers as `[client+tick_count] + argument`, so the item holds absolute ticks that never change afterwards, and it sets the option flags through a one-store setter (`mov [rcx+X],dl; ret`). `find_ground_item_ownership` matches those stores on the object whose id field `find_ground_items` found.
- Despawn and pickup both arrive as an obj delete from the server, around the despawn tick. Nothing in the item changes when it turns public.

## Item icons (`offsets/item_icon.rs`, `client/cache.rs`)

- Java `getSprite` is native `(out: &mut [control, sprite], id, qty, border, shadow, text mode, noted: u8, width, height, text: &string)`.
  - The client caches the sprite unless the item is noted, so the agent's calls cost the same as the inventory's own draws.
  - Native text mode 1 draws the number. Java's "when stackable" is decided by the caller.
  - The agent passes border 1, shadow `0x302020`, 36x32 and an empty string, which matches what the inventory shows.
- To find the function:
  1. Find the stack-number builder, the one function holding `<col=ffff00>`, `<col=ffffff>` and `<col=00ff80>` that compares with both thresholds.
  2. Its only caller is a chunk of the icon function. Use `chunk_root`, then check that the prologue homes `r8d` and `r9d`.
- The sprite is a shared pointer pair. The object has its pixel count at `+0` and its pixels at `+0x10`, as `0xAARRGGBB` words with alpha already applied. A pixel count other than width x height means there is no icon.
- An out-of-range id draws a default definition, so the agent refuses ids outside `0..65536`.

## Component fields (`decode/src/widgets.rs`)

- Model: the type is at 0xfc (1 means a model id), the id at 0x100, the rotation at 0x11c/0x120 and the zoom at 0x128. They were found on the certer's quiz, whose buttons hold models 8965-8967.
- The `DETAIL_*` offsets were found by correlation, because the native struct doesn't keep the Java field order. The same method works for any field the cache definition states:
  1. Run `injector widget-dump <pid> 1024` and `injector cache-file <pid> 3 <interface> <component> <out>`.
  2. Decode the definitions with Java `Widget.af`, the IF3 decoder.
  3. For each field, count how many components hold its value at each offset. A real field matches about 98-100%. A chance match shows up as a rate equal to the share of zeros.
- Width, height and their modes match only about 70%, because scripts resize most of the resizable interface.
- Listeners are vectors: onLoad at 0x358, mouseover at 0x448.
- Name (the menu target, Java's `opbase`): a string at 0x2c0, found by searching a prayer button for its `<col=ff9040>Thick Skin</col>`.
- Not found: target verb, border type, drag settings, the item quantity mode, and the model fields by correlation (no open interface had a model).

## Object definitions

- Transform opcodes 77 and 92 use 2-byte ids, and 97 and 98 use 3-byte ids. 92 and 98 end with a default id.
- An opcode the decoder doesn't know fails the whole definition silently, and the object then has no collision or options (missing 97 and 98 once hid doors).

## Definitions in memory

- Every definition lookup calls one cache reader with the config group in `r8d`. A lookup takes `(out: *mut [u64;2], id: edx)` and returns a {control, object} pair that `release` frees. Locs (6), varps (16) and varcs (19) take the id in `ecx` and return a pointer into the cache. A bad id gives a default definition.
- Found but unused (definitions now come from the disk cache): `NpcType::getModel(npc, out, seq, frame, seq2, frame2, overrides)`, which calls itself for an NPC's other forms; the skeletal check, the leaf `mov eax,[rcx+4]; shr eax,31; xor al,1; ret`, and the sequence frame count (`+0x48`) and array (`+0x50`); the model loader `(out, source = client+0x2570, id)`; `ModelData` lighting (vtable `+0x70`); generic animate `(out, 0x48-byte params)`; the spot animation and loc model builders; set-sequence `(client, actor, seq, delay)`, which works on any actor until the server overrides it.

## Frame (`offsets/frame.rs`, `client/frame.rs`; `0x1409211b0` in the 2026-11-05 build)

- The client has four renderer modes (0 to 3). In 0 and 2 the game thread presents its own frames. In 1 and 3 it hands them to a render thread, which calls `SwapBuffers`, so anything the agent does in the swap hook runs off the game thread there.
- The main loop calls `tick(app, f32)` once per iteration on the game thread (called from `0x14003b73a`). In order, it:
  1. Runs the update step `app->vtable[0xf0](app, bool)` zero or more times (a fixed-step loop).
  2. Asks the renderer whether it takes a frame (`0x140a55bb0`). If it does, runs the draw step `app->vtable[0xf8](app, f32)` with the tick's float in `xmm1`. The draw step builds the scene, the interfaces and the menu.
  3. In modes 0 and 2, presents through `present` (`0x140a5de30`), the one function that calls the `GDI32!SwapBuffers` import. In 1 and 3 the render thread calls `present` instead (from `0x140a55af3`; `0x140a54170` is the third caller).
- `find_frame`:
  - Takes the `SwapBuffers` import slot (or `OPENGL32!wglSwapBuffers`), then `present` as the single function that calls it.
  - Takes `tick` as the single caller of `present` with a virtual-call pair `[reg+d]` then `[reg+d+8]`, where the second passes a float in `xmm1`. The draw slot is `d+8`.
  - The float check is needed: the render thread's caller also has a `+0x10`/`+0x18` pair, on a member object.
- The renderer's frame function (`0x140598b30` in the current build) queues the scene, then the interfaces, on the thread that owns the OpenGL context (inline in modes 0 and 2). The interface step's painter, `(painter, context, width, height, scaling)` (`0x14059e300`), draws every interface in one batch, overhead text included. `find_interface_paint` takes it as the one function that uses the `"uUITextureSize"` uniform name.
- The agent detours `tick` only to reach the app object. On the first call it hooks `vtable[draw_slot]`, so the draw step's address is read rather than guessed. The draw step stays on the game thread in every mode, and returns with the frame's menu complete.

## Render loop (`offsets/render.rs`, `client/drawn.rs`; `0x14065d340` in the 2026-11-05 build)

- One scene loop calls a renderer virtual, `draw(renderer, renderable, orientation, xmm3 + 3 floats, x, y, z, tag, cycle, ...)`, for every renderable it draws, about 1500 times a frame. Almost all calls are static locs. NPCs, players and animated locs are a handful.
  - x, y and z are relative to the camera, and the floats are the camera's yaw and pitch sines and cosines.
  - The tag is the 64-bit argument at `entry rsp+0x58`, and the client cycle is at `+0x60`. For locs, `(tag >> 20) & 0xffff` is the loc id.
- Order inside:
  1. Build the model through the renderable's vtable slot 0 with the cycle, then cache its box for the orientation (`0x14064a3b0`).
  2. Cull it against the view, using the projection settings at `[renderer+0x630c60]` and the model's radius.
  3. Mouse picking: a ray against the model's box, then per-triangle tests. A hit adds the tag to the under-mouse list (`0x14065aa80`).
  4. Classify the render pass: `pass(renderer, renderable, model, tag)`, recognised by returning 4 for tag -2 and 5 for tag -3. It is the one call that sees the renderable and the posed model together, and the draw makes it only for models that survived culling.
  5. Subtract the animation height (renderable vtable `+0x50`) from the height, submit to the GPU through renderer vtable `+0x48`, then release the draw's use of the model.
- Posed models (NPCs, players, animated locs) have the transient flag `model+0x21c` set, which the draw tests right after its GPU submit. They are all posed into one reused scratch model, so its vertices belong to whichever renderable was posed last. Cached models (static locs) are pushed onto the vector at `renderer+0x643d98` the first time they are drawn, with `model+0x218` set to that frame's id.
- Models come from `make_shared`: the control block is always `model - 0x20`, with the use count at `+8` and the weak count at `+0xc`.
- The model's vertices stay in model space; the rotated boxes are cached per orientation at `model+0x238`.
- `find_render` finds `pass` by its returns, then `draw` as the caller of `pass` whose entry stores `r8d` (the orientation) at `[rsp+0x18]`, then the transient flag as the first byte compare after a register call in `draw`.
- The other caller of `pass` is the placed draw (`0x666b20` from the 243.1 image base), `(renderer, renderable, matrix*, orientation, x, height, z, tag, cycle, extra, target, flag)`. The client draws every renderable of a world entity's view (a boat, with its crew, its objects and the player aboard) through it. x, height and z are in the boat's own map, and the 4x4 float matrix maps them to view space (across, up, distance; the last row is the translation). `find_placed_draw` picks it as the caller of `pass` other than `draw` whose head is `mov rax,rsp` followed by stores of `r9d`, `r8` and `rdx` into the home slots.

## World entities (`decode/src/world.rs`)

- A world entity is a boat: a map of its own (a world view with its own scene, base and players) placed in the main view. The client's world-view table holds every view; the main view's table at `+0xe0` maps a view id to its entity. A player aboard has the boat's view id as their own, so their tile is in the boat's map.
- Entity: `+0x2c` view id, `+0x80` its view, `+0x88` heading (2048 units a turn), `+0x8c`/`+0x90` position in the main view's fine units, `+0x98` its type.
- A boat point p (fine units in its map) is at `R(heading) (p - centre) + position` in the main view, with `R` turning `(x, y)` into `(x cos + y sin, y cos - x sin)`. The centre is `size * 64` plus the type's offsets at `+0xc8`/`+0xcc` (config opcodes 4 and 5; -64 and 0 for the boat tested). The view's size in tiles sits 8 bytes before its base.
- The type holds the config id at `+0x20` (the cache's config index 2, archive 72) and the hull at `+0xd0`: x and y offsets, then width and length (opcodes 6 to 9), in fine units before turning by the heading. The y offset is the stern's distance behind the position (negative), so a sloop (config 3: 0, -256, 384, 1280) reaches 7 tiles ahead of its position and 3 behind; verified by the bow stopping against rocks 7 tiles ahead.
- These offsets are constants from 243.1, not rules; check them first when boat projection or `Host.boat` breaks on a new build.

## Popout strip

Interface 728, mounted in every layout's root. Its scripts are the game's own bytecode, read from the cache at runtime.

- Entries are children of `728:6`, slots 0 to 2, from enum 4067: XP Tracker (interface 729), Loot Tools (650), Hiscores (894). Clicking one sends a button packet; the server answers with varbit 13090 (0 closed, else entry + 1) and mounts or closes the interface under `728:9`. The server enables only those three slots.
- Script 5354 redraws everything. It runs 5355, which sizes the strip (wide when something is mounted under `728:9`) and calls 5356, which creates the entries 36 apart and leaves the next free top in local 2.
- A lookup takes an id and returns a pointer to a `{control, object}` pair, with the reference count at `control+0x8` (`offsets/script_runs.rs` for scripts, used by the event runner and script calls alike; `offsets/scripts.rs` for sprites). An empty object draws nothing.
- A script holds four arrays of the same length (opcodes, ints, 24-byte strings, longs), each as a count and a pointer. A sprite is a count, an owner, a pointer to ARGB pixels, then width and height, offset, and full size.
- Component opcodes used by our panels, as read from the settings scripts: 1005 stops clicks reaching what is underneath, 1107 tiles a sprite, 1119 flips it, 1403 and 1404 run when the mouse enters and leaves, and 4109 returns a text's width in a font.
- Loot opcodes: 7601 counts sources, 7602 names one, 7604 gives its kills. 7605 (start, count, mode) starts a query and 7606 reads it: mode 1 is sources, 2 and 3 are single kills, of which the client keeps 7608. 7609 and 7611 (1-based) read a source's items by name, 7610 and 7612 a kill's by id. 7613 clears, 7614 and 7615 delete by name and by id. 7616 and 7617 add and remove an ignored item, 7622 and 7623 a source.
- The ignore lists exist twice: in the client's store and in string vectors 2 (items) and 1 (sources), which scripts 7200 and 1792 rebuild from the store. Vectors 3 and 4 are the hidden and highlighted ground items, changed through 7222 and 7221. Vector opcodes: 7406 reads, 7407 counts.
- Hiscore opcodes: 7812 picks the source (0 players), 7800 (name, type) looks up, 7809 is the state (1 loading, 2 loaded, 3 failed), 7811 the error. Ranks (7803, 7807, 7813) are one too low.
- Opcode 6900 names the player a menu option was used on, and anything the client handled last otherwise. 5015 is our own name.
- Setting a client variable that doesn't exist (43, 50) still goes through the client's setters.
- The Settings window (134) empties its search (varcstr 417) while opening unless varbit 16073 is 1. Pressing its Search box (134:11) sets that, keeps the text and sends the click. The server needs that click: search results are numbered differently from a category's rows.
- Script 5357 decides whether the strip shows. On desktop, varbit 13982 is 1 when the player turned the popout off (13981 is the mobile setting, 1 for on), and it also hides when 5358 finds no entry left. The interface stays mounted either way, also after a world hop.
- The client ignores a script that writes varbit 13090, so only the server's value ever shows there.
- `find_sprite_lookup` finds where a component picks between its two sprite fields and takes the next call; it holds on every archived build.

## Render switches (`offsets/hider.rs`)

- The client's Lua plugin API (`osrs.Entity`) has `render3D(bool)`, `render2D(bool)` and `renderProjectiles(bool)`. Every renderable has a hidden byte (`+0x1c` in 243.1): `render3D` stores the negated value into the actor's, `renderProjectiles` into each projectile's. The scene's per-renderable helper (called from the tile drawer for every slot) returns before drawing and mouse picking when it is set, so a hidden thing can't be clicked. Actors also have a 2D byte (`+0x3a0` in 243.1), nonzero to draw hitsplats, health bars and head icons; the 2D pass skips an actor whose byte is 0. Overhead text ignores that byte: a separate function (`find_overhead_text`, `0x14008aba0` in 243.1, `fn(client, actor, point, is_player)`) queues up to 50 texts for the frame, for players and NPCs, so the agent hooks it and skips actors whose byte is 0. The rule holds from 239.1. An actor's own spot animations (a `std::vector` at `+0x6f0` in the 2026-12-14 build, `0x18` bytes an entry, the renderable at `+0x10`) are separate renderables with the actor's tag, drawn by one function (`find_actor_spot_anims`, `0x1400751b0`, `fn(client, view, actor, tint, height, tag)`) that ignores the actor's hidden byte, so the agent hooks that too. Overhead text is the actor's string at `+0x2d8` (243.1), for NPCs and players alike; a countdown at `+0x2f4`, set to 100 when an NPC says something, empties the string when it reaches 0, so a non-empty string is text on screen now.
- `find_hider` takes the hidden byte from the negated store in both setters and requires them to agree, and the 2D byte from `render2D`'s store that isn't into the Lua object itself. It holds from 232.1; older builds register the bindings differently.
- The predicates (`isOnlineFriend`, `isFriendChat`, `isGroup` for clan, `isIgnored`, `isFollower`, `isLocalFollower`, `isDead`) are members of the Lua entity, `bool f(entity*)`. The entity is small: the actor index at `+8` (the rule checks every predicate reads it there) and a player flag at `+0xc` that only lookups through the shared actor getter read (0 means NPC). The agent calls them with a zeroed 32-byte entity holding just the index; it only calls `isDead` for NPCs.
- `isDead` only reads memory, so the injector does the same for `Npc.dead` (`decode/src/world.rs`). The actor's hitpoints and other bars are a linked list at `+0x388` (count at `+0x398`, a node's value at `+0x18`). A bar has its definition at `+0x8` (the id first) and its updates, oldest first, in the same kind of list at `+0x10`. An actor is dead when its hitpoints bar's newest update has 0 at both `+0x4` and `+0x8`. `isDead` only looks at bar 0, the 30 px one, and misses big monsters (Scurrius has bar 20, 120 px), so the injector takes every bar whose front sprite (definition `+0x20`) is in the default hitpoints series: 2176 for 30 px, 2186 for 120 px, two sprites a width. Its end, 2191, is assumed from the widths.
- The draw's tag holds the entity type in bits 16 to 18: 0 player, 1 NPC, 2 loc, 3 item pile. The renderable vtables: static loc model `0xc15f90`, animated loc `0xc16620`, player `0xbaafb0`, NPC `0xbab388`, item pile `0xbaa520` (243.1).

- A bridge tile (Java's `Tile.bridge`) keeps the ground floor's own tile below it at `+0x170` (`find_tile_below`): the client moves the tiles above one plane down and still draws the lower tile's locs. The whole Grand Exchange is built this way, and its paving is locs on the lower tiles, not ground. Only the hider walks them; `Loc` lists don't include them.
- The scene draw starts its plane loops at an `i32` in the scene, the lowest drawn plane (`+0x54d54` in 243.1). `find_lowest_plane` finds its setter: the function that stores its second argument in the scene, then compares the scene's width before any call. It holds from 231.1, the oldest build with a scene rule match.
- The scene draws its ground through two neighbouring virtuals of one renderer class, flat tiles then shaped ones (`0x14066dd00` and `0x14066e2c0` in the 2026-12-14 build). For each triangle they first test the mouse, which sets the tile "Walk here" uses, then draw unless it has no texture (-1) and its first colour is 12345678. The flat one takes texture and colours as arguments 7 and 8; the shaped one reads them from the tile model (`+0x7c`, `+0x38`). The triangle draws themselves are shared with models. `find_ground` holds from 241.1; older builds have another shape.
- The minimap (`offsets/minimap_draw.rs`; addresses from the 2026-12-14 build) is drawn by `0x140312740`: the rotated picture, highlighted tiles (`0x140312d20`), icons (`0x140312e90`), ground items, NPCs, boats, players, hint arrows, then the destination flag. All dots go through `0x140314fc0`, whose seventh argument is the type (0 to 4 players, 5 item, 6 NPC); it takes its name string by value and frees it. State 2 or 5 at `+0x64b0` draws a black map.
- The picture is painted by `0x140311860` when the floor differs from the one stored at `+0xc`; the game itself stores -1 there to force it. It paints each tile (`0x1406b7370`), then walls and object sprites, the sprites through a method of the canvas at `+0x6478`. A tile holds its underlay id at `+0x140` and overlay id at `+0x144`, 0 for none. A flat tile has one minimap colour, so only those ids tell which kind it is; a shaped tile's model has both colours.
- The low-memory flag (`client+0x2498` in the 2026-12-14 build), set only by the `lowmem` start-up argument, drops the alternative models of locs, some idle animations and audio quality, and starts the scene at the lowest plane with locs. No texture or ground-decoration use was found. The login packet carries it to the server.

## Definitions on disk (`decode/src/js5.rs`, `decode/src/definitions.rs`, `client/definitions.rs`)

- The client keeps the classic disk cache in the following files: `main_file_cache.dat2` (520-byte sectors) and one `main_file_cache.idx<N>` per index, held open while it runs. Configs are index 2: locs are group 6 and varbits group 14, both bzip2 containers split into one file per id. The reference table (index 255, group 2) is protocol 7.
- Loc opcode 96 is the decoration height (one unsigned byte, `def+0x134` in memory).
- Game vals are index 24: one group per `ipc::state::game_val` kind, one file per id, holding the name.
- Models are index 7 (group = model id), animation frames index 0 (group = frame id >> 16, file = frame id & 0xffff) and framemaps index 1; NPCs are config group 9 and sequences group 12. Model files come in four formats, picked by the last two bytes (`FF FD`, `FF FE`, `FF FF`, otherwise the original).
- A face the client never draws (lit `faceColors3 == -2`): untextured unless its render type is 0, 1 or 3, textured unless it is 0 or 1; a transparency of -1 makes the type 2 and -2 makes it 3 (`ModelData.ev` in the Java client).
- An NPC with one model uses it as it is; several are merged, which drops unused vertices and duplicate coordinates and pulls texture-triangle vertices into the label groups, so it moves animation origins.
- Objs are config group 10. Opcodes 97/98, 139/140 and 148/149 are the link and template of noted, bought and placeholder copies; a copy with a template takes its linked obj's name.
- The client's in-memory definition caches (locs, varbits) are LRU hash tables in `.data`, found but unused: a lookup hit reorders the LRU list and a miss decodes and may evict, so only the game thread may call it. A node holds the id at `+0`, the `{control, definition}` pair at `+8` and the next node of its bucket at `+0x40`; a loc definition holds its id at `+8`. The multiloc transform reads the varbit at `def+0x150`, the varp at `def+0x154` and the ids at `def+0x148` (count at `def+0x140`).

## NPC head icons (`offsets/values.rs` `find_npc_head_icons`)

- The NPC holds a pointer at `+0x760` to a 0x90-byte object of two `std::vector<int>` with inline storage for 8: archive ids at `+0` and sprite indices at `+0x48`. Unset slots are -1.
- Archive 440 is the prayer icons: sprite 0 protects from melee, 1 from missiles and 2 from magic.
- The rule matches the clear function: `mov r,[rcx+X]; test; je; mov qword [rcx+X],0; lea rcx,[r+V]; call F; mov rcx,r; call F`.
- Only icons the server sets are read. Default icons from the NPC's definition are not.

## Native highlights (`offsets/highlights.rs`; test-only until something uses it)

- The client draws entity and tile highlights itself in the 3D renderer (render targets `ObjectHighlight_SilhouetteRT`, `_OutlineRT`, `ObjectHighlightOcclusion`), configured per channel: colour (RGBA), `outlineWidth`, model and tile outline and fill, `alwaysOnTop`, `showInsideEdges`, `swOnly`, `snapToGrid`, `ignoreRebuild`, `saveToFile`. Game content drives it from CS2 (`highlight_npc_on`, `highlight_loc_on`, `highlight_tile_on`, `highlight_*_setup(channel, colour, ..., flags)`; the hover highlight setting is `mouseover_entity_highlight`, channel 9 yellow `0xc0c000` for NPCs and 10 cyan `0x00c0c0` for locs), and the client's Lua plugin system (sol2, mod.io or the `::luaplugin` dev command) binds the same engine as `highlightNpcOn`, `highlightTileOn`, `highlightChannelConfigure` and so on.
- Anchor: each plugin binding is registered by `lea rdx` of its name, with the binding's function pointer loaded by the `lea rax` just before. The thunk pops three ints from the Lua stack and calls the engine's function with the manager `[client global] + 0x896c0` (243.1) and the three ints in reverse order of popping. The rule takes the first direct call after the `add rcx`; NPC on/off is tested on `archive/` only.
- The Obj and Tile thunks first call a shared argument helper, so their first direct call isn't the engine function; skip that helper before extending the rule to them. `highlightObjTypeOff` and `highlightChannelConfigure` didn't fit the thunk shape in a byte scan and weren't traced.
