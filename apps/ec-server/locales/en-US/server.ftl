## ec-server command line (en-US, reference locale).

server-about = elec-craft multi-user server
server-arg-db = Database: a SQLite file, or "mysql" (connection from EC_MYSQL_URL or the file mysql.url)
server-arg-listen = Address and port to listen on
server-arg-user = User name
server-arg-role = Role: viewer (read only), editor or admin (can also create projects)
server-cmd-serve = Run the server
server-cmd-user = Manage user accounts
server-cmd-user-add = Create a user or change a user's password and role; the password is read from standard input
server-cmd-user-list = List user accounts
server-cmd-user-remove = Remove a user account
server-password-prompt = Password (one line from standard input):
server-no-password = No password was given.
server-user-saved = Saved user { $user } with role { $role }.
server-user-removed = Removed user { $user }.
server-user-unknown = There is no user { $user }.
server-no-users = Warning: no user accounts exist yet. Create one with "ec-server user add <NAME> --role admin".
server-bind-failed = Cannot listen on { $addr }: { $detail }
