## ec-cli user interface (en-US, reference locale).

cli-about = elec-craft command-line tool: electrical engineering data from the command line.

## Help layout

cli-heading-usage = Usage:
cli-heading-commands = Commands
cli-heading-arguments = Arguments
cli-heading-options = Options
cli-value-command = COMMAND

## Global options

cli-arg-help = Show help
cli-arg-version = Show version
cli-arg-db = Project database: a SQLite file (default: { $default }), or "mysql" to use the MySQL database configured in $EC_MYSQL_URL or ./mysql.url
cli-arg-lang = User interface language (for example en-US); defaults to $EC_LANG or en-US
cli-arg-project = Project code (optional when the database holds exactly one project)

## Commands

cli-cmd-project = Manage projects
cli-cmd-project-create = Create a project
cli-cmd-project-list = List projects
cli-cmd-node = Manage the function (=), location (+) and product (-) structure
cli-cmd-node-add = Add a structure node
cli-cmd-node-list = List structure nodes
cli-cmd-article = Manage articles (part numbers)
cli-cmd-article-add = Add an article with its pin template
cli-cmd-article-list = List articles
cli-cmd-attribute = Manage extensible attributes
cli-cmd-attribute-define = Define an attribute
cli-cmd-attribute-list = List attribute definitions
cli-cmd-device = Manage devices
cli-cmd-device-add = Add a device
cli-cmd-device-list = List devices
cli-cmd-device-show = Show a device with its attributes and pins
cli-cmd-device-rename = Change the tag of a device
cli-cmd-device-add-pin = Add a pin to a device
cli-cmd-device-set = Set an attribute of a device (omit the value to clear it)
cli-cmd-strip = Manage terminal strips
cli-cmd-strip-add = Add a terminal strip
cli-cmd-strip-list = List terminal strips
cli-cmd-strip-show = Show the terminals of a strip
cli-cmd-strip-add-terminals = Append numbered terminals to a strip
cli-cmd-strip-allocate = Route connections through free terminals of a strip (adding terminals as needed): all connections leaving the strip's location, or the one between FROM and TO
cli-cmd-strip-renumber = Renumber all terminals of a strip in order
cli-cmd-terminal = Manage terminals
cli-cmd-terminal-bridge = Put a terminal into a bridge group (omit the group to remove it)
cli-cmd-terminal-rename = Rename a terminal
cli-cmd-terminal-move = Move a terminal to another position in its strip
cli-cmd-cable-type = Manage cable types
cli-cmd-cable-type-add = Add a cable type
cli-cmd-cable-type-list = List cable types
cli-cmd-cable = Manage cables
cli-cmd-cable-add = Add a cable
cli-cmd-cable-list = List cables
cli-cmd-cable-show = Show the cores of a cable and the connections they carry
cli-cmd-cable-edit = Change the type or length of a cable
cli-cmd-report = Create a report: print it, or write it to a CSV, Excel or PDF file
cli-cmd-connect = Connect two pins
cli-cmd-disconnect = Remove the connection between two pins
cli-cmd-connection = Manage connections
cli-cmd-connection-list = List connections
cli-cmd-connection-core = Assign a cable core to a connection (omit the core to clear it)
cli-cmd-potential = Show and name potentials
cli-cmd-potential-list = List potentials
cli-cmd-potential-name = Name the potential of a pin (omit the name to clear it)
cli-cmd-pin = Show pins
cli-cmd-pin-list = List pins with their potentials
cli-cmd-delete = Delete an object and everything that depends on it
cli-cmd-check = Check the project for consistency issues
cli-cmd-undo = Undo the last command
cli-cmd-redo = Redo the last undone command
cli-cmd-history = Show the command history
cli-cmd-sheet = Manage schematic sheets
cli-cmd-sheet-add = Add a sheet
cli-cmd-sheet-list = List sheets
cli-cmd-sheet-show = Show the symbols and wires of a sheet
cli-cmd-place = Place a symbol on a sheet (creates a new auto-numbered device unless --device is given)
cli-cmd-symbol = Edit placed symbols
cli-cmd-symbol-move = Move a symbol
cli-cmd-symbol-rotate = Rotate a symbol
cli-cmd-symbol-delete = Delete a symbol (the device is kept)
cli-cmd-wire = Draw and delete wires
cli-cmd-wire-draw = Draw a wire between two drawn pins (creates the connection if needed)
cli-cmd-wire-delete = Delete the wires of a connection (the connection is kept)
cli-cmd-demo = Create a generated demo / benchmark project
cli-cmd-sheet-edit = Change the number, title or function of a sheet
cli-cmd-sheet-delete = Delete a sheet with its symbols and wires (devices and connections are kept)
cli-cmd-wire-route = Set the bend points of a wire (omit --points to restore automatic routing)
cli-cmd-wire-draw-missing = Draw wires for all connections whose pins are drawn but not wired
cli-cmd-export = Export the project to other file formats
cli-cmd-export-pdf = Export schematic sheets to a PDF file, one page per sheet
cli-cmd-export-visio = Export sheets, terminal diagrams and cable diagrams to a Visio drawing (.vsdx); without options everything is exported
cli-cmd-library = Manage the symbol library
cli-cmd-library-list = List available symbols
cli-cmd-library-show = Show the pins of a symbol
cli-cmd-library-export = Export project symbols to a symbol library file
cli-cmd-library-import = Import symbols from a symbol library file into the project
cli-cmd-library-delete = Delete a project symbol (a built-in symbol of the same name applies again)

## Arguments

cli-arg-project-code = Unique project code
cli-arg-project-name = Project name
cli-arg-aspect = Aspect: function, location or product
cli-arg-node-code = Node code, for example A1
cli-arg-parent = Designation of the parent node, for example =A1
cli-arg-description = Description
cli-arg-part-number = Part number
cli-arg-manufacturer = Manufacturer
cli-arg-pins = Comma-separated pin names, for example A1,A2,13,14
cli-arg-attribute-key = Attribute key
cli-arg-attribute-type = Value type: text, integer, real or boolean
cli-arg-attribute-value = Attribute value
cli-arg-unit = Unit, for example V
cli-arg-function = Function node designation, for example =A1
cli-arg-location = Location node designation, for example +L1
cli-arg-product = Product node designation, for example -A1
cli-arg-device-tag = Device tag, for example K1 (with --auto-number: the letter code, for example K)
cli-arg-article = Part number of the article
cli-arg-auto-number = Append the next free number to the tag
cli-arg-device = Device designation, for example =A1+L1-K1
cli-arg-new-tag = New tag
cli-arg-pin-name = Pin name
cli-arg-strip-tag = Strip tag, for example X1
cli-arg-strip = Strip designation, for example =A1+L1-X1
cli-arg-count = Number of terminals
cli-arg-start = First terminal number (default: 1)
cli-arg-terminal = Terminal designation, for example =A1+L1-X1:3
cli-arg-bridge-group = Bridge group number
cli-arg-terminal-name = New terminal name
cli-arg-position = Position in the strip, starting at 1
cli-arg-cable = Cable designation, for example -W1
cli-arg-report-kind = Report: terminals, wiring, cables or bom
cli-arg-report-format = File format: xlsx, pdf or csv (default: from the file extension)
cli-arg-report-output = Output file; without it the report is printed
cli-arg-visio-output = Output file (.vsdx)
cli-arg-pdf-output = Output file (.pdf)
cli-arg-pdf-sheet = Sheet number to export (repeat for several sheets; default: all sheets)
cli-arg-visio-sheets = Include the schematic sheets
cli-arg-visio-terminals = Include the terminal diagrams
cli-arg-visio-cables = Include the cable diagrams
cli-arg-cable-type-name = Cable type name
cli-arg-cores = Comma-separated core names, for example BK,BU,GNYE
cli-arg-cross-section = Cross-section in mm²
cli-arg-shielded = The cable is shielded
cli-arg-cable-tag = Cable tag, for example W1
cli-arg-cable-type = Cable type name
cli-arg-length = Length in m
cli-arg-from = Pin designation of one end, for example =A1+L1-K1:A1
cli-arg-to = Pin designation of the other end
cli-arg-core = Core designation, for example =A1+L1-W1:BK
cli-arg-color = Wire color
cli-arg-pin = Pin designation
cli-arg-potential-name = Potential name, for example L+
cli-arg-designation = Designation of the object to delete
cli-arg-sheet-number = Sheet number
cli-arg-title = Title
cli-arg-width = Sheet width in mm (default: A3 landscape)
cli-arg-height = Sheet height in mm (default: A3 landscape)
cli-arg-columns = Number of columns for cross-references (default: 10)
cli-arg-symbol-name = Symbol name (see "library list")
cli-arg-x = X position in mm
cli-arg-y = Y position in mm
cli-arg-place-device = Designation of an existing device to draw (default: create a new device)
cli-arg-rotation = Rotation in degrees: 0, 90, 180 or 270
cli-arg-symbol-sheet = Sheet number, when the device is drawn on several sheets
cli-arg-symbol-filter = Library symbol, when the device is drawn with several symbols
cli-arg-demo-devices = Number of devices (default: 10000)
cli-arg-demo-symbols = Number of symbols on sheet 1 (default: 5000)
cli-arg-new-sheet-number = New sheet number
cli-arg-points = Bend points as x,y;x,y;… in mm
cli-arg-library-symbol = Symbol name
cli-arg-library-file = Symbol library file (JSON)
cli-arg-library-all = Include built-in symbols

## Table columns

cli-col-code = Code
cli-col-name = Name
cli-col-designation = Designation
cli-col-aspect = Aspect
cli-col-description = Description
cli-col-part-number = Part number
cli-col-manufacturer = Manufacturer
cli-col-pins = Pins
cli-col-pin = Pin
cli-col-key = Key
cli-col-type = Type
cli-col-unit = Unit
cli-col-value = Value
cli-col-article = Article
cli-col-terminals = Terminals
cli-col-terminal = Terminal
cli-col-bridge = Bridge
cli-col-potential = Potential
cli-col-connected-to = Connected to
cli-col-cross-section = Cross-section (mm²)
cli-col-shielded = Shielded
cli-col-cores = Cores
cli-col-cores-used = Cores used
cli-col-length = Length (m)
cli-col-from = From
cli-col-to = To
cli-col-core = Core
cli-col-color = Color
cli-col-connections = Connections
cli-col-number = No.
cli-col-command = Command
cli-col-state = State
cli-col-title = Title
cli-col-function = Function
cli-col-symbols = Symbols
cli-col-wires = Wires
cli-col-symbol = Symbol
cli-col-role = Role
cli-col-position = Position
cli-col-location = Location
cli-col-cross-reference = Cross-references
cli-role-main = main
cli-role-auxiliary = contact image
cli-col-source = Source
cli-col-letter-code = Letter code
cli-col-used = Used
cli-col-direction = Direction
cli-source-builtin = built-in
cli-source-project = project
cli-source-override = project (replaces built-in)
cli-direction-up = up
cli-direction-down = down
cli-direction-left = left
cli-direction-right = right

cli-yes = yes
cli-no = no
cli-empty = (none)
cli-state-done = done
cli-state-undone = undone

## Results

cli-project-created = Created project { $code }.
cli-created = Created { $kind } { $designation }.
cli-updated = Updated { $kind } { $designation }.
cli-deleted = Deleted { $kind } { $designation }.
cli-terminals-added = Added { $count ->
        [one] 1 terminal
       *[other] { $count } terminals
    } to { $strip } ({ $first } to { $last }).
cli-terminals-renumbered = Renumbered the terminals of { $strip }.
cli-connected = Connected { $from } to { $to }.
cli-disconnected = Disconnected { $from } from { $to }.
cli-core-assigned = Assigned core { $core } to the connection { $from } to { $to }.
cli-core-cleared = Removed the core from the connection { $from } to { $to }.
cli-potential-named = Named the potential of { $pin } "{ $name }".
cli-potential-unnamed = Removed the name of the potential of { $pin }.
cli-undone = Undone: { $command }.
cli-redone = Redone: { $command }.
cli-check-ok = No issues found.
cli-sheet-created = Created sheet { $number }.
cli-symbol-placed = Placed { $designation } at { $location }.
cli-wire-drawn = Drew a wire from { $from } to { $to }.
cli-wire-deleted = Deleted the wires between { $from } and { $to }.
cli-demo-created = Created demo project { $code } with { $devices } devices and { $symbols } symbols.
cli-sheet-updated = Updated sheet { $number }.
cli-sheet-deleted = Deleted sheet { $number }.
cli-wire-routed = Changed the route of the wire between { $from } and { $to }.
cli-wires-drawn = { $count ->
        [one] Drew 1 missing wire.
       *[other] Drew { $count } missing wires.
    }
cli-symbol-summary = Symbol { $name }, letter code { $code }, { $shapes } shapes.
cli-library-exported = Exported { $count } symbols to { $file }.
cli-library-imported = Imported { $count } symbols from { $file }.
cli-allocated = Routed { $count } connections through { $strip }.
cli-allocate-none = No connection leaves the location of { $strip }; nothing to allocate.
cli-report-written = Wrote { $report } ({ $rows } rows) to { $file }.
cli-pdf-written = Wrote { $pages ->
        [one] 1 sheet
       *[other] { $pages } sheets
    } to { $file }.
cli-visio-written = Wrote a Visio drawing with { $pages ->
        [one] 1 page
       *[other] { $pages } pages
    } to { $file }.
cli-check-issues = { $count ->
        [one] 1 issue found:
       *[other] { $count } issues found:
    }

## Errors

cli-error-prefix = Error:
cli-error-no-project = No project selected. Use --project <CODE>.
cli-error-no-mysql-url = No MySQL connection configured. Set EC_MYSQL_URL or create the file mysql.url.
cli-error-attribute-value = "{ $value }" is not a valid { $type } for attribute "{ $key }".
cli-error-invalid-value = Invalid value "{ $value }" for { $arg }.
cli-error-unknown-argument = Unknown argument "{ $arg }". Use --help to see the available options.
cli-error-unknown-command = Unknown command "{ $command }". Use --help to see the available commands.
cli-error-missing-argument = Missing required argument: { $arg }.
cli-error-usage = { $detail }
cli-error-pin-not-drawn = Pin "{ $pin }" is not drawn on any sheet.
cli-error-symbol-ambiguous = Device "{ $device }" is drawn several times; use --sheet or --symbol.
cli-error-wire-not-unique = The connection { $from } – { $to } is not drawn by exactly one wire.
cli-error-points = Invalid bend points "{ $points }"; expected x,y;x,y.
cli-error-file = Cannot access the file { $file }: { $detail }
cli-error-report-format = Cannot tell the report format from { $file }; use --format.
cli-error-report-output = Excel and PDF reports need an output file (--output).
cli-error-library-format = { $file } is not a symbol library file.
cli-error-library-version = The symbol library file has version { $version }, which this program does not support.
