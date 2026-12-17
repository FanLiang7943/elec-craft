## Shared messages of the core crates (en-US, reference locale).

## Object kinds

kind-project = project
kind-node = structure node
kind-article = article
kind-attribute = attribute
kind-device = device
kind-pin = pin
kind-strip = terminal strip
kind-terminal = terminal
kind-cable-type = cable type
kind-cable = cable
kind-core = core
kind-connection = connection
kind-potential = potential
kind-designation = designation
kind-sheet = sheet
kind-symbol = symbol
kind-wire = wire
kind-symbol-def = symbol definition
kind-object = object

## Fields

field-code = code
field-tag = tag
field-name = name
field-aspect = aspect
field-parent = parent node
field-placement = placement
field-count = count
field-pin = pin
field-core = core
field-value = value
field-symbol = symbol
field-position = position
field-connection = connection
field-other = value

## Aspects

aspect-function = function
aspect-location = location
aspect-product = product

## Attribute value types

type-text = text
type-integer = integer
type-real = real number
type-boolean = boolean
type-other = value

## Domain errors

error-not-found = Cannot find { $kind } "{ $id }".
error-duplicate = The { $kind } "{ $value }" already exists.
error-invalid-value = Invalid { $field }: "{ $value }".
error-in-use = The { $kind } "{ $id }" is still in use.
error-type-mismatch = Attribute "{ $key }" expects a value of type { $expected }.
error-nothing-to-undo = Nothing to undo.
error-nothing-to-redo = Nothing to redo.
error-locked = The { $kind } "{ $id }" is being edited by { $user }.
error-stale = The { $kind } "{ $id }" was changed by another user in the meantime. Your view is up to date now; please repeat the action.
error-connection-drawn = The connection { $connection } is drawn on a sheet; place a terminal symbol in the schematic instead.

## Storage errors

store-project-not-found = Cannot find project "{ $code }".
store-duplicate-project = A project with code "{ $code }" already exists.
store-conflict = The { $kind } "{ $id }" was modified by someone else. Reload and try again.
store-corrupt = The stored data is invalid: { $detail }
store-backend = Storage error: { $detail }

## Consistency check results

issue-duplicate-designation = Designation "{ $designation }" is used more than once.
issue-potential-name-conflict = One potential has several names: { $names }.
issue-core-used-twice = Core "{ $core }" carries { $count } connections.
issue-pin-shown-twice = Pin "{ $pin }" is drawn on more than one symbol.
issue-multiple-main-symbols = Device "{ $device }" has more than one main symbol.
issue-unknown-symbol = Device "{ $device }" uses the unknown symbol "{ $symbol }".
issue-off-sheet-without-target = The off-sheet connection { $connection } is not continued on another sheet.
issue-connection-not-drawn = The connection { $connection } is not drawn although both pins are on sheets.

## Command names (history)

command-create-node = Create structure node
command-create-article = Create article
command-define-attribute = Define attribute
command-create-device = Create device
command-rename-device = Rename device
command-set-device-description = Set device description
command-add-pin = Add pin
command-set-attribute = Set attribute
command-create-strip = Create terminal strip
command-add-terminals = Add terminals
command-renumber-terminals = Renumber terminals
command-set-bridge = Set terminal bridge
command-rename-terminal = Rename terminal
command-move-terminal = Move terminal
command-update-cable = Edit cable
command-allocate-terminals = Allocate terminals
command-revert = Undo or redo
command-undo = Undo
command-redo = Redo
command-create-cable-type = Create cable type
command-create-cable = Create cable
command-connect = Connect
command-assign-core = Assign core
command-update-connection = Edit connection
command-name-potential = Name potential
command-delete = Delete
command-create-sheet = Create sheet
command-place-symbol = Place symbol
command-move-symbol = Move symbol
command-rotate-symbol = Rotate symbol
command-draw-wire = Draw wire
command-batch = Edit
command-save-symbol = Save symbol
command-update-sheet = Edit sheet
command-set-wire-vertices = Edit wire route
