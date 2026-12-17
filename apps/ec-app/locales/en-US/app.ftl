## ec-app user interface (en-US, reference locale).

app-title = elec-craft
app-subtitle = Electrical engineering data platform

## Start page

home-source = Data source
home-local = Local database
home-server = Multi-user server
home-database = Database file
home-database-hint = A SQLite file (created if it does not exist), or "mysql" for the configured MySQL database.
home-open-database = Open database
home-no-mysql-url = No MySQL connection configured. Set EC_MYSQL_URL or create the file mysql.url.
home-logged-in = Logged in to { $url } as { $user } ({ $role }).
home-projects = Projects
home-search = Search code or name
home-new-project = New project…
home-open-project = Open
home-refresh = Refresh
home-col-code = Code
home-col-name = Name
home-no-projects = No projects yet. Use "New project…" to create one.
home-not-connected-local = Open a database on the left to see its projects.
home-not-connected-server = Log in on the left to see the projects on the server.
home-open-hint = Double-click a project or press Enter to open it.
home-status-local = Local database: { $db }
home-status-server = Server { $url }: { $user } ({ $role })
home-status-offline = Server { $url }: not logged in

## Dialogs

dialog-new-project = New project
dialog-new-sheet = New sheet
dialog-new-strip = New terminal strip
dialog-new-cable = New cable
dialog-new-cable-type = New cable type
dialog-sheet-number = Sheet number
dialog-sheet-title = Title
dialog-tag = Tag
dialog-placement = Function / location
dialog-type-name = Name
dialog-type-cores = Cores
dialog-type-cores-hint = for example 1, 2, 3, PE
dialog-type-cross-section = Cross-section (mm²)
dialog-create = Create
dialog-create-open = Create and open
dialog-cancel = Cancel
dialog-close = Close

## Dock tabs

tab-pages = Pages
tab-structure = Structure
tab-schematic = Schematic
tab-worksheet = Worksheet
tab-symbols = Symbols
tab-issues = Issues
tab-terminals = Terminals
tab-cables = Cables
tab-reports = Reports

## Menus

menu-file = File
menu-new-project = New project…
menu-open-project = Open project…
menu-close-project = Close project
menu-export = Export report
menu-export-sheets-pdf = Export sheets to PDF
menu-pdf-all = All sheets
menu-pdf-current = Current sheet
menu-export-visio = Export to Visio
menu-visio-all = Everything
menu-visio-sheets = Schematic sheets
menu-visio-terminals = Terminal diagrams
menu-visio-cables = Cable diagrams
menu-exit = Exit
menu-edit = Edit
menu-undo = Undo
menu-redo = Redo
menu-delete = Delete selection
menu-insert = Insert
menu-insert-sheet = Sheet…
menu-insert-strip = Terminal strip…
menu-insert-cable = Cable…
menu-insert-cable-type = Cable type…
menu-tools = Tools
menu-allocate = Allocate terminals (current strip)
menu-renumber = Renumber terminals (current strip)
menu-check = Check project
menu-view = View
menu-fit = Fit to window
menu-reset-layout = Reset panel layout
menu-diagnostics = Diagnostics
menu-cpu-reference = CPU reference renderer
menu-continuous = Continuous repaint (measure FPS)
menu-help = Help
menu-shortcuts = Keyboard shortcuts
menu-about = About elec-craft

## Toolbar

toolbar-undo = Undo
toolbar-redo = Redo

## Keyboard shortcuts window

keys-rotate = R
keys-delete = Del
keys-delete-wire = Shift+Del
keys-escape = Esc
keys-pan = Right or middle drag
keys-zoom = Mouse wheel
keys-edit-cell = Double-click
shortcut-rotate = Rotate the symbol being placed or the selected symbol
shortcut-delete = Delete the selected symbol or wire (pointer over the sheet)
shortcut-delete-wire = Delete the selected wire together with its connection
shortcut-escape = Cancel the current action and return to Select
shortcut-pan = Pan the sheet
shortcut-zoom = Zoom the sheet
shortcut-edit-cell = Edit a table cell (Enter confirms, Esc cancels)

## About window

about-version = Version
about-source = Data source
about-renderer = Renderer
about-font = Font
about-triangles = Triangles on the sheet
about-frame = Frame time
about-source-local = Local database { $db }
about-source-server = Server { $url }

## Pages

pages-add = New sheet…
pages-hint = Click a sheet to open it. Right-click a sheet to change its number and title or to delete it.
pages-empty = No sheets yet.
pages-edit = Edit number and title
pages-delete = Delete sheet (devices and connections are kept)
pages-apply = Apply
pages-cancel = Cancel
pages-entry = { $number }  { $title }  ({ $symbols ->
        [one] 1 symbol
       *[other] { $symbols } symbols
    })

## Schematic editor

schematic-no-sheet = Add a sheet in the Pages panel to start drawing.
tool-select = Select
tool-place = Place
tool-wire = Wire
tool-symbol = Symbol
tool-rotation = { $degrees }°
tool-place-for-selected = As contact image of the selected device
tool-auto-route = Auto-route wire
hint-select = Click to select. Drag a symbol to move it, drag a wire segment to re-route it. R rotates, Delete removes, Shift+Delete removes a wire with its connection. Right-drag pans, scroll zooms. Dashed red lines are connections without a wire.
hint-place = Click to place the symbol; a new device is numbered automatically. R rotates, Esc ends.
hint-wire-start = Click the first pin of the wire.
hint-wire-end = Click the second pin (on any sheet). Esc cancels.
canvas-position = x { NUMBER($x, minimumFractionDigits: 1) }  y { NUMBER($y, minimumFractionDigits: 1) }  { $location }   Zoom { $zoom } %

symbol-coil = Coil
symbol-no_contact = Normally open contact
symbol-nc_contact = Normally closed contact
symbol-terminal = Terminal

## Symbol editor

symbols-choose = Choose a symbol on the left or create a new one.
symbols-new-name = New symbol name
symbols-new = New
symbols-source-builtin = built-in
symbols-source-project = project
symbols-source-override = project, replaces built-in
symbols-name = Name
symbols-letter-code = Letter code
symbols-used = Used { $count } times
symbols-save = Save
symbols-revert = Revert
symbols-delete = Delete
symbols-delete-hint = Deletes the project symbol; a built-in symbol of the same name applies again.
symbols-tool-select = Select / move
symbols-tool-line = Line
symbols-tool-rect = Rectangle
symbols-tool-circle = Circle
symbols-tool-pin = Pin
symbols-hint = Drag to draw shapes (0.5 mm grid); click to place pins (4 mm grid). Select an element and press Delete to remove it, or drag it to move it.
symbols-pins = Pins ({ $count })
symbols-remove-pin = Remove
symbols-position = x { $x }  y { $y } mm
direction-up = up
direction-down = down
direction-left = left
direction-right = right

## Issues

issues-none = No issues found.
issues-count = { $count ->
        [one] 1 issue. Click an entry to show it.
       *[other] { $count } issues. Click an entry to show it.
    }
issues-draw-missing = Draw missing wires ({ $count })

## Worksheet

worksheet-filter = Filter (all words must match)
worksheet-all-columns = All columns
worksheet-count = { $visible } of { $total } rows, { $selected } selected
worksheet-copy = Copy
worksheet-copied = Copied { $rows ->
        [one] 1 row
       *[other] { $rows } rows
    } to the clipboard.
worksheet-columns = Columns
worksheet-editable-column = { $title } *
worksheet-hint = Click a row to select it; Ctrl+click adds or removes rows, Shift+click selects a range, Ctrl+A selects all shown rows. Double-click a cell in a column marked * to edit it (Enter confirms, Esc cancels). Fill and Replace change the selected rows at once and can be undone in one step; Replace works on all shown rows when nothing is selected. Copy puts the shown columns into the clipboard for Excel.
worksheet-edit-column = Column
worksheet-value = Value (empty clears)
worksheet-fill = Fill selected ({ $count })
worksheet-find = Find
worksheet-replace-with = Replace with
worksheet-match-case = Match case
worksheet-replace = Replace ({ $count } rows)
worksheet-replaced = Replaced { $count ->
        [one] 1 occurrence
       *[other] { $count } occurrences
    }.
worksheet-nothing = Nothing to change: the rows already have this value.
worksheet-empty = There are no objects of this kind yet.
worksheet-no-match = No rows match the filter.

## Structure tree

tree-aspect-function = Function (=)
tree-aspect-location = Location (+)
tree-aspect-product = Product (-)
tree-empty = (none)
tree-device-count = { $count ->
        [one] 1 device
       *[other] { $count } devices
    }

## Status bar

status-fps = { $fps } FPS
status-frame = { $ms } ms CPU per frame
status-sheet = Sheet { $sheet } { $title } ({ $symbols ->
        [one] 1 symbol
       *[other] { $symbols } symbols
    })
status-renderer-gpu = GPU: { $adapter }
status-renderer-cpu = CPU reference renderer
status-no-font = No CJK font found (set EC_CJK_FONT)
status-selected = Selected: { $designation }

## Messages

msg-done = Done: { $command }.
msg-undone = Undone: { $command }.
msg-redone = Redone: { $command }.

## Shared widgets

widget-none = (none)

## Terminals panel

terminals-add-strip = New terminal strip…
terminals-no-strips = No terminal strips yet.
terminals-strip-entry = { $strip }  ({ $count })
terminals-choose = Choose a terminal strip on the left or add a new one.
terminals-add = Add terminals
terminals-renumber = Renumber
terminals-allocate = Allocate connections ({ $count })
terminals-allocate-hint = Routes every connection between this strip's location and another location through a free terminal; terminals are added when none are free. Connections drawn on a sheet are not included.
terminals-delete-strip = Delete strip
terminals-selected = Selected terminal:
terminals-move-up = Move up
terminals-move-down = Move down
terminals-delete-terminal = Delete terminal
terminals-hint = Click a terminal to select it. Double-click a terminal name or bridge group to edit it; press Enter to confirm or Esc to cancel. An empty bridge group removes the bridge.
terminals-col-position = Pos.
terminals-col-terminal = Terminal
terminals-col-bridge = Bridge
terminals-col-external = External (pin 1)
terminals-col-internal = Internal (pin 2)
terminals-col-potential = Potential

## Cables panel

cables-add = New cable…
cables-none = No cables yet.
cables-entry = { $cable }  { $type }  { $used }/{ $cores }
cables-choose = Choose a cable on the left or add a new one.
cables-types = Cable types ({ $count })
cables-type-add = New cable type…
cables-shielded = shielded
cables-type = Type
cables-length = Length (m)
cables-delete = Delete cable
cables-hint = Changing the type replaces the cores; this is only possible while no core carries a connection.
cables-col-core = Core
cables-col-from = From
cables-col-to = To
cables-col-potential = Potential
cables-col-action = Connection
cables-release = Release
cables-assign = Assign a connection…
cables-no-free-connections = All connections already have a core.

## Reports panel

reports-folder = Folder
reports-export-xlsx = Export Excel
reports-export-pdf = Export PDF
reports-export-csv = Export CSV
reports-summary = { $rows } rows. The preview shows the same content as the exported files.
reports-written = Wrote { $report } ({ $rows } rows) to { $file }.
pdf-written = Wrote { $pages ->
        [one] 1 sheet
       *[other] { $pages } sheets
    } to { $file }.
visio-written = Wrote a Visio drawing with { $pages ->
        [one] 1 page
       *[other] { $pages } pages
    } to { $file }.
reports-write-failed = Cannot write { $file }: { $detail }

## Multi-user server

login-url = Server address
login-user = User name
login-password = Password
login-button = Log in
login-logout = Log out
role-viewer = viewer
role-editor = editor
role-admin = admin
status-remote = { $user } ({ $role }) on the server
pages-locked-by = {"  "}– being edited by { $user }
